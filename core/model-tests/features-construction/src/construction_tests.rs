// SPDX-License-Identifier: MIT
//! Construction planes, axes and points against analytic expectations,
//! through the JSON commands, with a kernel that knows the geometry of
//! extruded rectangles and circles (`GeoKernel`).

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::analysis::PhysicalProperties;
use mitcad_model::datum::{
    CurveGeometry, PathParameter, PathPoint, SurfaceGeometry, SurfacePoint, Vec3,
};
use mitcad_model::exchange::{BodyKind, ExportBody, ExportOptions, MeshTolerance, TriangleMesh};
use mitcad_model::ids::FeatureUid;
use mitcad_model::internal::datum::{add, norm, scale, sub, unit};
use mitcad_model::internal::profile::{cross, dot};
use mitcad_model::kernel::{
    BooleanOp, BooleanOutput, BooleanPiece, BoundingBox, ExtrudeSpec, FilletSet, Kernel,
    KernelError,
};
use mitcad_model::profile::{ProfileRegion, SegmentGeometry, SketchFrame};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::topo::{EdgeName, FaceName, RoleKey, SegmentKey, VertexName};
use mitcad_model::transform::{Instance, Transform};
use mitcad_model_api::{AnalysisApi, DocumentApi, ScriptApi};

/// An extrusion as the kernel received it.
#[derive(Debug)]
struct Prism {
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

#[derive(Debug, Clone)]
pub(crate) struct GeoShape {
    mock: MockShape,
    prisms: Vec<Arc<Prism>>,
}

impl GeoShape {
    /// The shape's bounds (the mock's), for the tests of other modules.
    pub(crate) fn bounds(&self) -> Option<BoundingBox> {
        self.mock.bounds
    }
}

/// The mock kernel plus geometry: faces, edges and vertices of extruded
/// rectangles and circles (before booleans change them), and physical
/// properties from bounding boxes.
#[derive(Default)]
pub(crate) struct GeoKernel {
    pub(crate) mock: MockKernel,
    /// The sides of extruded circles as cones of this half-angle (radians),
    /// their radius the circle's at the middle of the extrusion: for the
    /// tangent planes of cones (mitcad#1779).
    cone: Option<f64>,
    /// The sides of extruded circles as spheres of the circle's radius
    /// about the middle of the extrusion: for planes perpendicular to a
    /// sphere at a point (mitcad#2111).
    sphere: bool,
}

fn failed(message: impl Into<String>) -> KernelError {
    KernelError::Failed(message.into())
}

fn close(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
}

impl GeoKernel {
    fn prism<'a>(&self, shape: &'a GeoShape, face: &FaceName) -> Result<&'a Prism, KernelError> {
        if self.mock.count_faces(&shape.mock, face)? == 0 {
            return Err(failed(format!("the body has no face {face}")));
        }
        shape
            .prisms
            .iter()
            .find(|p| p.feature == face.feature)
            .map(|p| &**p)
            .ok_or_else(|| failed(format!("no geometry for {face}")))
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
}

impl Kernel for GeoKernel {
    type Shape = GeoShape;

    fn extrude(&self, spec: &ExtrudeSpec<'_>) -> Result<GeoShape, KernelError> {
        let mock = self.mock.extrude(spec)?;
        Ok(GeoShape {
            mock,
            prisms: vec![Arc::new(Prism {
                feature: spec.feature,
                frame: spec.frame,
                regions: spec.regions.to_vec(),
                direction: spec.direction,
                start: spec.start,
                end: spec.end,
            })],
        })
    }

    fn solids(&self, shape: &GeoShape) -> Result<Vec<GeoShape>, KernelError> {
        Ok(self
            .mock
            .solids(&shape.mock)?
            .into_iter()
            .map(|mock| GeoShape {
                mock,
                prisms: shape.prisms.clone(),
            })
            .collect())
    }

    fn transform_shape(
        &self,
        shape: &GeoShape,
        transform: &Transform,
        instance: Option<Instance>,
    ) -> Result<GeoShape, KernelError> {
        let mock = self
            .mock
            .transform_shape(&shape.mock, transform, instance)?;
        let prisms = shape
            .prisms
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
            .collect();
        Ok(GeoShape { mock, prisms })
    }

    fn boolean(
        &self,
        op: BooleanOp,
        targets: &[&GeoShape],
        tool: &GeoShape,
    ) -> Result<BooleanOutput<GeoShape>, KernelError> {
        let mocks: Vec<&MockShape> = targets.iter().map(|t| &t.mock).collect();
        let output = self.mock.boolean(op, &mocks, &tool.mock)?;
        Ok(BooleanOutput {
            pieces: output
                .pieces
                .into_iter()
                .map(|piece| {
                    let mut prisms: Vec<Arc<Prism>> = piece
                        .sources
                        .iter()
                        .flat_map(|i| targets[*i].prisms.clone())
                        .collect();
                    prisms.extend(tool.prisms.clone());
                    BooleanPiece {
                        shape: GeoShape {
                            mock: piece.shape,
                            prisms,
                        },
                        sources: piece.sources,
                    }
                })
                .collect(),
            touched: output.touched,
        })
    }

    fn fillet(
        &self,
        feature: FeatureUid,
        body: &GeoShape,
        sets: &[FilletSet<'_>],
        rolling_ball_corners: bool,
    ) -> Result<GeoShape, KernelError> {
        Ok(GeoShape {
            mock: self
                .mock
                .fillet(feature, &body.mock, sets, rolling_ball_corners)?,
            prisms: body.prisms.clone(),
        })
    }

    fn count_edges(&self, shape: &GeoShape, edge: &EdgeName) -> usize {
        self.mock.count_edges(&shape.mock, edge)
    }

    fn count_faces(&self, shape: &GeoShape, face: &FaceName) -> Result<usize, KernelError> {
        self.mock.count_faces(&shape.mock, face)
    }

    fn bounding_box(&self, shape: &GeoShape) -> Result<Option<BoundingBox>, KernelError> {
        self.mock.bounding_box(&shape.mock)
    }

    // Exports in a coordinate system's frame (mitcad#1775): the mock's.

    fn body_kind(&self, shape: &GeoShape) -> Result<BodyKind, KernelError> {
        self.mock.body_kind(&shape.mock)
    }

    fn write_file(
        &self,
        path: &str,
        bodies: &[ExportBody<'_, GeoShape>],
        options: &ExportOptions,
    ) -> Result<(), KernelError> {
        let mocks: Vec<ExportBody<'_, MockShape>> = bodies
            .iter()
            .map(|b| ExportBody {
                name: b.name,
                color: b.color,
                shape: &b.shape.mock,
                placements: b.placements,
                face_colors: b.face_colors,
            })
            .collect();
        self.mock.write_file(path, &mocks, options)
    }

    fn triangle_mesh(
        &self,
        shape: &GeoShape,
        tolerance: &MeshTolerance,
    ) -> Result<TriangleMesh, KernelError> {
        self.mock.triangle_mesh(&shape.mock, tolerance)
    }

    fn face_geometry(
        &self,
        shape: &GeoShape,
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
                if self.sphere {
                    return Ok(SurfaceGeometry::Sphere {
                        center: origin,
                        radius: *radius,
                    });
                }
                Ok(match self.cone {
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

    fn edge_geometry(
        &self,
        shape: &GeoShape,
        edge: &EdgeName,
    ) -> Result<CurveGeometry, KernelError> {
        match self.mock.count_edges(&shape.mock, edge) {
            0 => return Err(failed(format!("the body has no edge {edge}"))),
            1 => {}
            n => return Err(failed(format!("{edge} names {n} edges"))),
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
            .ok_or_else(|| failed(format!("no geometry for {edge}")))?;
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
                let corner = Self::corner(first, second)
                    .ok_or_else(|| failed(format!("{edge} has no corner")))?;
                Ok(CurveGeometry::Line {
                    start: prism.at(corner, prism.start),
                    end: prism.at(corner, prism.end),
                })
            }
            _ => Err(failed(format!("no geometry for {edge}"))),
        }
    }

    fn vertex_point(&self, shape: &GeoShape, vertex: &VertexName) -> Result<Vec3, KernelError> {
        let faces = vertex.faces();
        let prism = self.prism(shape, &faces[0])?;
        let offset = faces
            .iter()
            .find_map(|f| prism.cap(f))
            .ok_or_else(|| failed(format!("{vertex} has no cap")))?;
        let sides: Vec<&SegmentGeometry> = faces.iter().filter_map(|f| prism.side(f)).collect();
        let [first, second] = sides[..] else {
            return Err(failed(format!("{vertex} is not a corner")));
        };
        let corner =
            Self::corner(first, second).ok_or_else(|| failed(format!("{vertex} has no corner")))?;
        Ok(prism.at(corner, offset))
    }

    fn path_point(
        &self,
        shape: &GeoShape,
        edges: &[EdgeName],
        at: PathParameter,
    ) -> Result<PathPoint, KernelError> {
        let [edge] = edges else {
            return Err(failed("paths of one edge only"));
        };
        match self.edge_geometry(shape, edge)? {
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
            CurveGeometry::Other { .. } => Err(failed("no geometry")),
        }
    }

    fn face_point_normal(
        &self,
        shape: &GeoShape,
        face: &FaceName,
        near: Vec3,
    ) -> Result<SurfacePoint, KernelError> {
        match self.face_geometry(shape, face)? {
            SurfaceGeometry::Plane { origin, normal, .. } => Ok(SurfacePoint {
                point: sub(near, scale(normal, dot(sub(near, origin), normal))),
                normal,
            }),
            SurfaceGeometry::Cylinder {
                origin,
                axis,
                radius,
            } => {
                let on_axis = add(origin, scale(axis, dot(sub(near, origin), axis)));
                let out = unit(sub(near, on_axis)).ok_or_else(|| failed("on the axis"))?;
                Ok(SurfacePoint {
                    point: add(on_axis, scale(out, radius)),
                    normal: out,
                })
            }
            // The nearest point of the generator in the half-plane of
            // `near`.
            SurfaceGeometry::Cone {
                origin,
                axis,
                radius,
                half_angle,
            } => {
                let from = sub(near, origin);
                let out = unit(sub(from, scale(axis, dot(from, axis))))
                    .ok_or_else(|| failed("on the axis"))?;
                let (sin, cos) = half_angle.sin_cos();
                let start = add(origin, scale(out, radius));
                let along = add(scale(axis, cos), scale(out, sin));
                Ok(SurfacePoint {
                    point: add(start, scale(along, dot(sub(near, start), along))),
                    normal: sub(scale(out, cos), scale(axis, sin)),
                })
            }
            SurfaceGeometry::Sphere { center, radius } => {
                let out = unit(sub(near, center)).ok_or_else(|| failed("at the centre"))?;
                Ok(SurfacePoint {
                    point: add(center, scale(out, radius)),
                    normal: out,
                })
            }
            _ => Err(failed("no geometry")),
        }
    }

    fn physical_properties(
        &self,
        shape: &GeoShape,
        density: f64,
    ) -> Result<PhysicalProperties, KernelError> {
        let bounds = shape.mock.bounds.ok_or_else(|| failed("no bounds"))?;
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
}

// Commands and queries.

pub(crate) fn command(doc: &mut Document<GeoKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn command_error(doc: &mut Document<GeoKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} succeeded: {r}"))
        .unwrap_err()
        .to_string()
}

pub(crate) fn query(doc: &Document<GeoKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// Adds a construction feature; returns its uid and its feature query.
fn add_construction(
    doc: &mut Document<GeoKernel>,
    kind: &str,
    definition: &Value,
) -> (String, Value) {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": kind, "definition": definition}}),
    );
    let uid = added["uid"].as_str().unwrap().to_owned();
    let feature = query(doc, json!({"query": "feature", "uid": uid}));
    (uid, feature)
}

/// Adds a construction feature that evaluates; returns its uid.
fn construct(doc: &mut Document<GeoKernel>, kind: &str, definition: Value) -> String {
    let (uid, feature) = add_construction(doc, kind, &definition);
    assert_eq!(
        feature["status"], "ok",
        "{definition}: {}",
        feature["error"]
    );
    uid
}

fn plane(doc: &mut Document<GeoKernel>, definition: Value) -> Value {
    let uid = construct(doc, "construction_plane", definition);
    query(doc, json!({"query": "datum", "uid": uid}))
}

fn axis(doc: &mut Document<GeoKernel>, definition: Value) -> Value {
    let uid = construct(doc, "construction_axis", definition);
    query(doc, json!({"query": "datum", "uid": uid}))
}

fn point(doc: &mut Document<GeoKernel>, definition: Value) -> Value {
    let uid = construct(doc, "construction_point", definition);
    query(doc, json!({"query": "datum", "uid": uid}))
}

/// The error a construction feature fails with.
fn failure(doc: &mut Document<GeoKernel>, kind: &str, definition: Value) -> String {
    let (_, feature) = add_construction(doc, kind, &definition);
    feature["error"]
        .as_str()
        .unwrap_or_else(|| panic!("{definition} did not fail"))
        .to_owned()
}

#[track_caller]
pub(crate) fn assert_near(value: &Value, expected: Vec3) {
    let actual: Vec3 = std::array::from_fn(|i| value[i].as_f64().expect("a number"));
    assert!(
        norm(sub(actual, expected)) < 1e-9,
        "expected {expected:?}, got {actual:?}"
    );
}

pub(crate) const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
pub(crate) const FRONT: &str = "c1[c4,c2]";
pub(crate) const RIGHT: &str = "c2[c1,c3]";
pub(crate) const BACK: &str = "c3[c2,c4]";
pub(crate) const LEFT: &str = "c4[c3,c1]";

pub(crate) fn side(segment: &str) -> String {
    format!("F2:side({segment})")
}

pub(crate) fn top() -> String {
    format!("F2:end({REGION})")
}

fn bottom() -> String {
    format!("F2:start({REGION})")
}

pub(crate) fn face(name: &str) -> Value {
    json!({"body": "F2.b0", "face": name})
}

pub(crate) fn edge(a: &str, b: &str) -> Value {
    let name = EdgeName::new(a.parse().unwrap(), b.parse().unwrap());
    json!({"body": "F2.b0", "edge": name.to_string()})
}

pub(crate) fn vertex(faces: [&str; 3]) -> Value {
    let name = VertexName::new(faces.map(|f| f.parse::<FaceName>().unwrap())).unwrap();
    json!({"body": "F2.b0", "vertex": name.to_string()})
}

/// Sketch1 with a 60 x 40 rectangle at the origin, extruded 20 mm (d3):
/// the block x 0..60, y 0..40, z 0..20 (body F2.b0).
pub(crate) fn block() -> Document<GeoKernel> {
    let mut doc = Document::new(GeoKernel::default());
    command(
        &mut doc,
        json!([{"cmd": "sketch.create"},
               {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
               {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F1", "region": REGION}],
                "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}]),
    );
    doc
}

/// A 20 mm diameter circle at the origin extruded 40 mm (body F2.b0, side
/// face F2:side(c1)).
fn cylinder() -> Document<GeoKernel> {
    round(GeoKernel::default())
}

/// As [`cylinder`], its side a cone of `half_angle` (radians) about the Z
/// axis, of radius 10 at z = 20 and growing upwards.
fn cone(half_angle: f64) -> Document<GeoKernel> {
    round(GeoKernel {
        cone: Some(half_angle),
        ..GeoKernel::default()
    })
}

fn round(kernel: GeoKernel) -> Document<GeoKernel> {
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([{"cmd": "sketch.create"},
               {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 20},
               {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F1", "region": "r{c1}"}],
                "extent": {"type": "distance", "distance": 40}, "operation": "new_body"}}]),
    );
    doc
}

// Planes.

#[test]
fn offset_planes_follow_their_reference_and_parameters() {
    let mut doc = block();
    let above = plane(
        &mut doc,
        json!({"type": "offset", "plane": face(&top()), "distance": 10}),
    );
    assert_eq!(above["uid"], "F3");
    assert_eq!(above["name"], "Plane1");
    assert_near(&above["origin"], [0.0, 0.0, 30.0]);
    assert_near(&above["normal"], [0.0, 0.0, 1.0]);
    // A negative offset from the front face (outward -Y) goes into the block.
    let inside = plane(
        &mut doc,
        json!({"type": "offset", "plane": face(&side(FRONT)), "distance": -5}),
    );
    assert_near(&inside["origin"], [0.0, 5.0, 0.0]);
    assert_near(&inside["normal"], [0.0, -1.0, 0.0]);
    // From XZ (x = +X, y = -Z, normal +Y) the frame moves with the plane.
    let xz = plane(
        &mut doc,
        json!({"type": "offset", "plane": "xz", "distance": 20}),
    );
    assert_near(&xz["origin"], [0.0, 20.0, 0.0]);
    assert_near(&xz["x_axis"], [1.0, 0.0, 0.0]);
    assert_near(&xz["y_axis"], [0.0, 0.0, -1.0]);
    // A plane from a plane.
    let stacked = plane(
        &mut doc,
        json!({"type": "offset", "plane": "F3", "distance": 2.5}),
    );
    assert_near(&stacked["origin"], [0.0, 0.0, 32.5]);

    // The extrude distance is d3, the offset d4: both move the planes, and
    // only the features that depend on a change evaluate again.
    let changed = command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d3", "value": 25}),
    );
    assert_eq!(changed["recomputed"], 4, "the extrude and the planes on it");
    assert_near(
        &query(&doc, json!({"query": "datum", "uid": "F3"}))["origin"],
        [0.0, 0.0, 35.0],
    );
    assert_near(
        &query(&doc, json!({"query": "datum", "uid": "F6"}))["origin"],
        [0.0, 0.0, 37.5],
    );
    let changed = command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d4", "value": 1}),
    );
    assert_eq!(changed["recomputed"], 2, "Plane1 and the plane on it");
    assert_near(
        &query(&doc, json!({"query": "datum", "uid": "F6"}))["origin"],
        [0.0, 0.0, 28.5],
    );
    // Undo comes from the cache.
    let undone = command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(undone["recomputed"], 0);
    assert_near(
        &query(&doc, json!({"query": "datum", "uid": "F6"}))["origin"],
        [0.0, 0.0, 37.5],
    );
}

#[test]
fn planes_at_an_angle_turn_about_the_line() {
    let mut doc = block();
    // cons_plane_angle: through X, 30 degrees from XY.
    let tilted = plane(
        &mut doc,
        json!({"type": "angle", "line": "x", "angle": 30f64.to_radians(), "plane": "xy"}),
    );
    let (sin, cos) = 30f64.to_radians().sin_cos();
    assert_near(&tilted["normal"], [0.0, -sin, cos]);
    assert_near(&tilted["origin"], [0.0, 0.0, 0.0]);
    assert_near(&tilted["x_axis"], [1.0, 0.0, 0.0]);
    // About the block's vertical edge at (60, 40), 90 degrees from the
    // front face: the plane through the edge with the normal turned from
    // -Y about +Z to +X.
    let turned = plane(
        &mut doc,
        json!({"type": "angle", "line": edge(&side(RIGHT), &side(BACK)),
               "angle": 90f64.to_radians(), "plane": face(&side(FRONT))}),
    );
    assert_near(&turned["normal"], [1.0, 0.0, 0.0]);
    assert_near(&turned["origin"], [60.0, 40.0, 0.0]);
    let error = failure(
        &mut doc,
        "construction_plane",
        json!({"type": "angle", "line": "z", "angle": 0.5, "plane": "xy"}),
    );
    assert!(
        error.contains("at right angles to the reference plane"),
        "{error}"
    );
}

#[test]
fn tangent_planes_touch_the_cylinder() {
    let mut doc = cylinder();
    let cylinder = json!({"body": "F2.b0", "face": "F2:side(c1)"});
    // cons_plane_tangent: 0 degrees from XZ touches at +Y.
    let tangent = plane(
        &mut doc,
        json!({"type": "tangent", "face": cylinder, "angle": 0, "plane": "xz"}),
    );
    assert_near(&tangent["origin"], [0.0, 10.0, 0.0]);
    assert_near(&tangent["normal"], [0.0, 1.0, 0.0]);
    assert_near(&tangent["x_axis"], [1.0, 0.0, 0.0]);
    let turned = plane(
        &mut doc,
        json!({"type": "tangent", "face": cylinder, "angle": 90f64.to_radians(), "plane": "xz"}),
    );
    assert_near(&turned["origin"], [-10.0, 0.0, 0.0]);
    assert_near(&turned["normal"], [-1.0, 0.0, 0.0]);
    let error = failure(
        &mut doc,
        "construction_plane",
        json!({"type": "tangent", "face": {"body": "F2.b0", "face": "F2:end(r{c1})"},
               "angle": 0, "plane": "xz"}),
    );
    assert!(
        error.contains("cylindrical or conical face, not a plane face"),
        "{error}"
    );
}

#[test]
fn tangent_planes_of_cones_lean_with_the_surface() {
    let base = mitcad_model::datum::DatumPlane::from_normal([0.0; 3], [0.0, 1.0, 0.0], None);
    let half = 30f64.to_radians();
    let cone = SurfaceGeometry::Cone {
        origin: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        radius: 10.0,
        half_angle: half,
    };
    let plane = mitcad_model::internal::features::tangent(&cone, &base, 0.0).unwrap();
    let normal = plane.normal();
    assert!(norm(sub(normal, [0.0, half.cos(), -half.sin()])) < 1e-12);
    // The generator through (0, 10, 0) lies in the plane.
    let generator = add([0.0, 10.0, 0.0], [0.0, half.sin(), half.cos()]);
    assert!(plane.distance_to([0.0, 10.0, 0.0]).abs() < 1e-12);
    assert!(plane.distance_to(generator).abs() < 1e-12);
}

/// The signed distance of `point` from a plane of the datum query, along
/// its normal.
fn plane_distance(plane: &Value, point: Vec3) -> f64 {
    let at =
        |key: &str| -> Vec3 { std::array::from_fn(|i| plane[key][i].as_f64().expect("a number")) };
    dot(sub(point, at("origin")), at("normal"))
}

/// The datum of a construction plane added with `flip`.
fn flipped_plane(doc: &mut Document<GeoKernel>, definition: Value) -> Value {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": definition, "flip": true}}),
    );
    query(doc, json!({"query": "datum", "uid": added["uid"]}))
}

#[test]
fn tangent_planes_of_cylinders_move_along_their_normal_by_the_offset() {
    // mitcad#1779: positive away from the face, negative into it, 0 or none
    // where it touches.
    let mut doc = cylinder();
    let side = json!({"body": "F2.b0", "face": "F2:side(c1)"});
    let tangent = |offset: Option<f64>| {
        let mut definition = json!({"type": "tangent", "face": side, "angle": 0, "plane": "xz"});
        if let Some(offset) = offset {
            definition["offset"] = json!(offset);
        }
        definition
    };
    for (offset, y) in [
        (None, 10.0),
        (Some(0.0), 10.0),
        (Some(3.0), 13.0),
        (Some(-4.0), 6.0),
    ] {
        let moved = plane(&mut doc, tangent(offset));
        assert_near(&moved["origin"], [0.0, y, 0.0]);
        assert_near(&moved["normal"], [0.0, 1.0, 0.0]);
        assert_near(&moved["x_axis"], [1.0, 0.0, 0.0]);
    }
    // Flip turns the normal round, not the offset: still away from the face.
    let flipped = flipped_plane(&mut doc, tangent(Some(3.0)));
    assert_near(&flipped["origin"], [0.0, 13.0, 0.0]);
    assert_near(&flipped["normal"], [0.0, -1.0, 0.0]);

    // Tangent at a point: along the face's outward normal there.
    let at_point = |offset: Option<f64>| {
        let mut definition =
            json!({"type": "tangent_at_point", "face": side, "point": {"point": [20.0, 0.0, 5.0]}});
        if let Some(offset) = offset {
            definition["offset"] = json!(offset);
        }
        definition
    };
    for (offset, x) in [
        (None, 10.0),
        (Some(0.0), 10.0),
        (Some(2.0), 12.0),
        (Some(-2.5), 7.5),
    ] {
        let moved = plane(&mut doc, at_point(offset));
        assert_near(&moved["origin"], [x, 0.0, 5.0]);
        assert_near(&moved["normal"], [1.0, 0.0, 0.0]);
    }
}

#[test]
fn tangent_planes_of_cones_move_along_their_leaning_normal_by_the_offset() {
    // mitcad#1779 on a cone of 20 degrees (radius 10 at z = 20).
    let half = 20f64.to_radians();
    let (sin, cos) = half.sin_cos();
    let mut doc = cone(half);
    let side = json!({"body": "F2.b0", "face": "F2:side(c1)"});
    // The generator at +Y and the normal leaning down from it.
    let generator = [[0.0, 10.0, 20.0], [0.0, 10.0 + sin, 20.0 + cos]];
    let normal = [0.0, cos, -sin];
    let touching = plane(
        &mut doc,
        json!({"type": "tangent", "face": side, "angle": 0, "plane": "xz"}),
    );
    let x_axis: Vec3 = std::array::from_fn(|i| touching["x_axis"][i].as_f64().unwrap());
    for offset in [0.0, 5.0, -3.0] {
        let moved = plane(
            &mut doc,
            json!({"type": "tangent", "face": side, "angle": 0, "plane": "xz", "offset": offset}),
        );
        assert_near(&moved["normal"], normal);
        assert_near(&moved["x_axis"], x_axis);
        for point in generator {
            let distance = plane_distance(&moved, point);
            assert!(
                (distance + offset).abs() < 1e-9,
                "offset {offset}: the generator is {distance} from the plane"
            );
        }
    }

    // Tangent at a point beside the cone at +X: the generator's nearest
    // point, moved along the normal there.
    let touch = [10.0 + 20.0 * sin * sin, 0.0, 20.0 + 20.0 * sin * cos];
    let outward = [cos, 0.0, -sin];
    for offset in [0.0, 2.0, -1.5] {
        let moved = plane(
            &mut doc,
            json!({"type": "tangent_at_point", "face": side, "point": {"point": [30.0, 0.0, 20.0]},
                   "offset": offset}),
        );
        assert_near(&moved["normal"], outward);
        assert_near(&moved["origin"], add(touch, scale(outward, offset)));
    }
}

#[test]
fn a_tangent_plane_without_an_offset_is_saved_without_one() {
    // mitcad#1779: a design saved before the offset loads with none (0) and
    // is saved again as it was; an offset is a parameter of its own.
    let mut doc = cylinder();
    let side = json!({"body": "F2.b0", "face": "F2:side(c1)"});
    construct(
        &mut doc,
        "construction_plane",
        json!({"type": "tangent", "face": side, "angle": 0, "plane": "xz"}),
    );
    construct(
        &mut doc,
        "construction_plane",
        json!({"type": "tangent_at_point", "face": side, "point": {"point": [20.0, 0.0, 5.0]}}),
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let planes: Vec<&Value> = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["type"] == "construction_plane")
        .collect();
    assert_eq!(planes.len(), 2);
    for feature in &planes {
        assert!(feature["definition"].get("offset").is_none(), "{feature}");
    }
    let mut loaded = Document::from_json(&saved, GeoKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(
        query(&loaded, json!({"query": "datums"})),
        query(&doc, json!({"query": "datums"}))
    );

    // With an offset: written as its parameter, and loaded back.
    let uid = construct(
        &mut loaded,
        "construction_plane",
        json!({"type": "tangent", "face": side, "angle": 0, "plane": "xz", "offset": 4}),
    );
    let saved = loaded.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let with_offset = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid.as_str())
        .unwrap();
    let parameter = with_offset["definition"]["offset"]
        .as_str()
        .expect("the offset's parameter")
        .to_owned();
    let mut again = Document::from_json(&saved, GeoKernel::default()).unwrap();
    again.recompute();
    assert_eq!(again.to_json(), saved);
    assert_near(
        &query(&again, json!({"query": "datum", "uid": uid}))["origin"],
        [0.0, 14.0, 0.0],
    );
    command(
        &mut again,
        json!({"cmd": "set_parameter", "name": parameter, "value": -2}),
    );
    assert_near(
        &query(&again, json!({"query": "datum", "uid": uid}))["origin"],
        [0.0, 8.0, 0.0],
    );
}

#[test]
fn midplanes_lie_between_parallel_and_crossing_planes() {
    let mut doc = block();
    // cons_plane_midplane: between the faces x = 0 and x = 60.
    let middle = plane(
        &mut doc,
        json!({"type": "midplane", "plane1": face(&side(LEFT)), "plane2": face(&side(RIGHT))}),
    );
    assert_near(&middle["origin"], [30.0, 0.0, 0.0]);
    assert_near(&middle["normal"], [-1.0, 0.0, 0.0]);
    // Between the top and the right face: the 45 degree plane through
    // their edge, inside the block.
    let bisector = plane(
        &mut doc,
        json!({"type": "midplane", "plane1": face(&top()), "plane2": face(&side(RIGHT))}),
    );
    let s = std::f64::consts::FRAC_1_SQRT_2;
    assert_near(&bisector["normal"], [-s, 0.0, s]);
    assert_near(&bisector["origin"], [60.0, 0.0, 20.0]);
    let error = command_error(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "midplane", "plane1": "xy", "plane2": "xy"}}}),
    );
    assert!(error.contains("the origin XY is selected twice"), "{error}");
}

#[test]
fn planes_through_edges_and_points() {
    let mut doc = block();
    // Two edges of the top face meeting at (60, 0, 20).
    let top_face = plane(
        &mut doc,
        json!({"type": "two_edges", "line1": edge(&top(), &side(FRONT)),
               "line2": edge(&top(), &side(RIGHT))}),
    );
    assert_near(&top_face["normal"], [0.0, 0.0, 1.0]);
    assert_near(&top_face["origin"], [0.0, 0.0, 20.0]);
    assert_near(&top_face["x_axis"], [1.0, 0.0, 0.0]);
    // Two parallel edges: the front top and the back bottom edge.
    let diagonal = plane(
        &mut doc,
        json!({"type": "two_edges", "line1": edge(&top(), &side(FRONT)),
               "line2": edge(&bottom(), &side(BACK))}),
    );
    let n = unit([0.0, 1.0, 2.0]).unwrap();
    assert_near(&diagonal["normal"], n);
    let error = failure(
        &mut doc,
        "construction_plane",
        json!({"type": "two_edges", "line1": edge(&top(), &side(FRONT)),
               "line2": edge(&bottom(), &side(RIGHT))}),
    );
    assert!(
        error.contains("do not lie in one plane (they pass 20.000000 mm apart)"),
        "{error}"
    );

    // cons_plane_three_points: (60,0,0), (0,40,0), (0,0,20): 2x + 3y + 6z = 120.
    let corner = plane(
        &mut doc,
        json!({"type": "three_points",
               "point1": vertex([&side(FRONT), &side(RIGHT), &bottom()]),
               "point2": vertex([&side(BACK), &side(LEFT), &bottom()]),
               "point3": vertex([&side(LEFT), &side(FRONT), &top()])}),
    );
    assert_near(&corner["normal"], [2.0 / 7.0, 3.0 / 7.0, 6.0 / 7.0]);
    assert_near(&corner["origin"], [60.0, 0.0, 0.0]);
    let error = failure(
        &mut doc,
        "construction_plane",
        json!({"type": "three_points", "point1": "origin",
               "point2": vertex([&side(FRONT), &side(RIGHT), &bottom()]),
               "point3": vertex([&side(LEFT), &side(FRONT), &bottom()])}),
    );
    assert!(error.contains("lie on one line"), "{error}");

    // The front bottom edge (along X) and the back top corner.
    let leaning = plane(
        &mut doc,
        json!({"type": "edge_and_point", "line": edge(&bottom(), &side(FRONT)),
               "point": vertex([&side(BACK), &side(LEFT), &top()])}),
    );
    assert_near(&leaning["normal"], unit([0.0, -1.0, 2.0]).unwrap());
    assert_near(&leaning["origin"], [0.0, 0.0, 0.0]);
}

#[test]
fn planes_offset_through_a_point() {
    let mut doc = block();
    // Parallel to the XY plane through the top corner (0, 0, 20): the
    // frame is the XY plane's, moved up.
    let level = plane(
        &mut doc,
        json!({"type": "offset_through_point", "plane": "xy",
               "point": vertex([&side(LEFT), &side(FRONT), &top()])}),
    );
    assert_near(&level["normal"], [0.0, 0.0, 1.0]);
    assert_near(&level["origin"], [0.0, 0.0, 20.0]);
    assert_near(&level["x_axis"], [1.0, 0.0, 0.0]);
    // Parallel to the right side, through the origin point's feature at the
    // far corner (60, 0, 0).
    let corner = point(
        &mut doc,
        json!({"type": "point", "point": vertex([&side(FRONT), &side(RIGHT), &bottom()])}),
    );
    assert_near(&corner["point"], [60.0, 0.0, 0.0]);
    let through = plane(
        &mut doc,
        json!({"type": "offset_through_point", "plane": "yz", "point": "F4"}),
    );
    assert_near(&through["normal"], [1.0, 0.0, 0.0]);
    assert_near(&through["origin"], [60.0, 0.0, 0.0]);
    let error = command_error(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset_through_point", "plane": "xy", "point": "xy"}}}),
    );
    assert!(error.contains("is not a point or a vertex"), "{error}");
}

#[test]
fn planes_tangent_to_faces_and_along_paths() {
    let mut doc = cylinder();
    let off = point(&mut doc, json!({"type": "point", "point": "origin"}));
    assert_near(&off["point"], [0.0; 3]);
    let error = failure(
        &mut doc,
        "construction_plane",
        json!({"type": "tangent_at_point", "face": {"body": "F2.b0", "face": "F2:side(c1)"},
               "point": "F3"}),
    );
    assert!(error.contains("on the axis"), "{error}");
    let top_rim = json!({"body": "F2.b0", "edges": [EdgeName::new(
        "F2:end(r{c1})".parse().unwrap(), "F2:side(c1)".parse().unwrap()).to_string()]});
    let quarter = plane(
        &mut doc,
        json!({"type": "along_path", "path": top_rim, "distance": 0.25}),
    );
    assert_near(&quarter["origin"], [0.0, 10.0, 40.0]);
    assert_near(&quarter["normal"], [-1.0, 0.0, 0.0]);

    let mut doc = block();
    let tip = point(
        &mut doc,
        json!({"type": "point", "point": vertex([&side(RIGHT), &side(BACK), &top()])}),
    );
    assert_near(&tip["point"], [60.0, 40.0, 20.0]);
    let touching = plane(
        &mut doc,
        json!({"type": "tangent_at_point", "face": face(&side(FRONT)), "point": "F3"}),
    );
    assert_near(&touching["origin"], [60.0, 0.0, 20.0]);
    assert_near(&touching["normal"], [0.0, -1.0, 0.0]);
    let path = json!({"body": "F2.b0", "edges": [edge(&top(), &side(FRONT))["edge"]]});
    let along = plane(
        &mut doc,
        json!({"type": "along_path", "path": path, "distance": 0.25}),
    );
    assert_near(&along["origin"], [15.0, 0.0, 20.0]);
    assert_near(&along["normal"], [1.0, 0.0, 0.0]);
    let physical = plane(
        &mut doc,
        json!({"type": "along_path", "path": path, "distance": 50, "physical": true}),
    );
    assert_near(&physical["origin"], [50.0, 0.0, 20.0]);
    let normal = plane(
        &mut doc,
        json!({"type": "normal_at_point", "path": path, "point": "F3"}),
    );
    assert_near(&normal["origin"], [60.0, 0.0, 20.0]);
    assert_near(&normal["normal"], [1.0, 0.0, 0.0]);
}

#[test]
fn a_circle_path_runs_one_turn_from_its_start_angle() {
    // A circle that starts a quarter turn round (an imported seam, its
    // `start_angle`): the path is one whole turn from there, so its half
    // is opposite the start and its end is back at the start (the length
    // was once taken from the start angle plus a turn).
    let mut doc = Document::new(GeoKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0.0, 0.0]},
            {"id": "c2", "type": "circle", "center": "p1", "radius": 10.0,
             "start_angle": std::f64::consts::FRAC_PI_2}]}}),
    );
    let path = json!({"type": "sketch_curve", "sketch": "F1", "curve": "c2"});
    let start = point(
        &mut doc,
        json!({"type": "along_path", "path": path, "distance": 0.0}),
    );
    assert_near(&start["point"], [0.0, 10.0, 0.0]);
    let half = point(
        &mut doc,
        json!({"type": "along_path", "path": path, "distance": 0.5}),
    );
    assert_near(&half["point"], [0.0, -10.0, 0.0]);
    let end = point(
        &mut doc,
        json!({"type": "along_path", "path": path, "distance": 1.0}),
    );
    assert_near(&end["point"], [0.0, 10.0, 0.0]);
    let quarter = point(
        &mut doc,
        json!({"type": "along_path", "path": path, "distance": 0.25 * 20.0 * std::f64::consts::PI,
               "physical": true}),
    );
    assert_near(&quarter["point"], [-10.0, 0.0, 0.0]);
}

// Axes.

#[test]
fn axes_of_faces_planes_points_and_edges() {
    let mut doc = cylinder();
    let hole = axis(
        &mut doc,
        json!({"type": "circular_face", "face": {"body": "F2.b0", "face": "F2:side(c1)"}}),
    );
    assert_near(&hole["origin"], [0.0, 0.0, 20.0]);
    assert_near(&hole["direction"], [0.0, 0.0, 1.0]);
    let error = failure(
        &mut doc,
        "construction_axis",
        json!({"type": "circular_face", "face": {"body": "F2.b0", "face": "F2:end(r{c1})"}}),
    );
    assert!(
        error.contains("is not a cylinder, cone or torus (plane)"),
        "{error}"
    );

    let mut doc = block();
    // cons_axes: x = 30 and y = 20 meet along +Z.
    construct(
        &mut doc,
        "construction_plane",
        json!({"type": "offset", "plane": "yz", "distance": 30}),
    );
    construct(
        &mut doc,
        "construction_plane",
        json!({"type": "offset", "plane": "xz", "distance": 20}),
    );
    let planes = axis(
        &mut doc,
        json!({"type": "two_planes", "plane1": "F3", "plane2": "F4"}),
    );
    assert_near(&planes["direction"], [0.0, 0.0, 1.0]);
    assert_near(&planes["origin"], [30.0, 20.0, 0.0]);
    let diagonal = axis(
        &mut doc,
        json!({"type": "two_points", "point1": vertex([&side(LEFT), &side(FRONT), &bottom()]),
               "point2": vertex([&side(RIGHT), &side(BACK), &top()])}),
    );
    assert_near(&diagonal["direction"], unit([60.0, 40.0, 20.0]).unwrap());
    let vertical = axis(
        &mut doc,
        json!({"type": "edge", "edge": edge(&side(RIGHT), &side(BACK))}),
    );
    assert_near(&vertical["origin"], [60.0, 40.0, 0.0]);
    assert_near(&vertical["direction"], [0.0, 0.0, 1.0]);
    let above = point(
        &mut doc,
        json!({"type": "edge_and_plane", "line": "F7",
                                        "plane": {"body": "F2.b0", "face": top()}}),
    );
    assert_near(&above["point"], [60.0, 40.0, 20.0]);
    construct(
        &mut doc,
        "construction_point",
        json!({"type": "three_planes", "plane1": "F3", "plane2": "F4",
               "plane3": {"body": "F2.b0", "face": "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})"}}),
    );
    let at = axis(
        &mut doc,
        json!({"type": "perpendicular_at_point", "face": face(&side(FRONT)), "point": "F9"}),
    );
    assert_near(&at["origin"], [30.0, 0.0, 20.0]);
    assert_near(&at["direction"], [0.0, -1.0, 0.0]);
    let through = axis(
        &mut doc,
        json!({"type": "normal_to_face_at_point", "face": face(&side(FRONT)), "point": "F9"}),
    );
    assert_near(&through["origin"], [30.0, 20.0, 20.0]);
    assert_near(&through["direction"], [0.0, -1.0, 0.0]);
    let error = failure(
        &mut doc,
        "construction_axis",
        json!({"type": "two_planes", "plane1": "xy", "plane2": face(&top())}),
    );
    assert!(error.contains("parallel"), "{error}");
}

// Points.

#[test]
fn points_at_intersections_and_centres() {
    let mut doc = cylinder();
    let centre = point(
        &mut doc,
        json!({"type": "center", "entity": {"body": "F2.b0", "edge": EdgeName::new(
            "F2:end(r{c1})".parse().unwrap(), "F2:side(c1)".parse().unwrap()).to_string()}}),
    );
    assert_near(&centre["point"], [0.0, 0.0, 40.0]);
    // cons_points: the three origin planes meet at the origin.
    let origin = point(
        &mut doc,
        json!({"type": "three_planes", "plane1": "xy", "plane2": "yz", "plane3": "xz"}),
    );
    assert_near(&origin["point"], [0.0; 3]);
    let error = failure(
        &mut doc,
        "construction_point",
        json!({"type": "center", "entity": {"body": "F2.b0", "face": "F2:end(r{c1})"}}),
    );
    assert!(
        error.contains("is not a sphere or a torus (plane)"),
        "{error}"
    );

    let mut doc = block();
    // Extended lines meet: the top front edge and the left front edge.
    let corner = point(
        &mut doc,
        json!({"type": "two_edges", "line1": edge(&top(), &side(FRONT)),
               "line2": edge(&side(LEFT), &side(FRONT))}),
    );
    assert_near(&corner["point"], [0.0, 0.0, 20.0]);
    let skew = failure(
        &mut doc,
        "construction_point",
        json!({"type": "two_edges", "line1": edge(&top(), &side(FRONT)),
               "line2": edge(&side(RIGHT), &side(BACK))}),
    );
    assert!(
        skew.contains("do not meet (they pass 40.000000 mm apart)"),
        "{skew}"
    );
    let crossing = point(
        &mut doc,
        json!({"type": "edge_and_plane", "line": "z",
               "plane": {"body": "F2.b0", "face": top()}}),
    );
    assert_near(&crossing["point"], [0.0, 0.0, 20.0]);
    let parallel = failure(
        &mut doc,
        "construction_point",
        json!({"type": "edge_and_plane", "line": "x", "plane": "xy"}),
    );
    assert!(parallel.contains("parallel to the plane"), "{parallel}");
    let path = json!({"body": "F2.b0", "edges": [edge(&top(), &side(FRONT))["edge"]]});
    let half = point(
        &mut doc,
        json!({"type": "along_path", "path": path, "distance": 0.5}),
    );
    assert_near(&half["point"], [30.0, 0.0, 20.0]);
    let beyond = point(
        &mut doc,
        json!({"type": "along_path", "path": path, "distance": 1.5}),
    );
    assert_near(&beyond["point"], [90.0, 0.0, 20.0]);
}

#[test]
fn fixed_datums_take_their_numbers() {
    let mut doc = Document::new(GeoKernel::default());
    // The frame is normalized and y made perpendicular to x.
    let plane = plane(
        &mut doc,
        json!({"type": "fixed", "origin": [1, 2, 3], "x_axis": [2, 0, 0], "y_axis": [1, 1, 0]}),
    );
    assert_near(&plane["origin"], [1.0, 2.0, 3.0]);
    assert_near(&plane["x_axis"], [1.0, 0.0, 0.0]);
    assert_near(&plane["y_axis"], [0.0, 1.0, 0.0]);
    let axis = axis(
        &mut doc,
        json!({"type": "fixed", "origin": [0, 0, 1], "direction": [0, 3, 4]}),
    );
    assert_near(&axis["direction"], [0.0, 0.6, 0.8]);
    let point = point(&mut doc, json!({"type": "fixed", "point": [4, 5, 6]}));
    assert_near(&point["point"], [4.0, 5.0, 6.0]);
    // Flipped: the normal and the direction reverse, the x axis stays.
    let flipped = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane", "flip": true,
               "definition": {"type": "offset", "plane": "xy", "distance": 5}}}),
    );
    let flipped = query(&doc, json!({"query": "datum", "uid": flipped["uid"]}));
    assert_near(&flipped["normal"], [0.0, 0.0, -1.0]);
    assert_near(&flipped["x_axis"], [1.0, 0.0, 0.0]);
    assert_near(&flipped["origin"], [0.0, 0.0, 5.0]);
    let reversed = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_axis", "flip": true,
               "definition": {"type": "edge", "edge": "z"}}}),
    );
    let reversed = query(&doc, json!({"query": "datum", "uid": reversed["uid"]}));
    assert_near(&reversed["direction"], [0.0, 0.0, -1.0]);
    assert_eq!(
        doc.query(&json!({"query": "feature", "uid": "F5"}).to_string())
            .map(|f| serde_json::from_str::<Value>(&f).unwrap()["def"]["flip"].clone())
            .unwrap(),
        json!(true)
    );
    for (kind, definition, expected) in [
        (
            "construction_plane",
            json!({"type": "fixed", "origin": [0, 0, 0], "x_axis": [1, 0, 0], "y_axis": [2, 0, 0]}),
            "the plane's y axis is zero or along its x axis",
        ),
        (
            "construction_axis",
            json!({"type": "fixed", "origin": [0, 0, 0], "direction": [0, 0, 0]}),
            "the axis's direction is zero",
        ),
    ] {
        let error = command_error(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": kind, "definition": definition}}),
        );
        assert!(error.contains(expected), "{error}");
    }
}

// References, timeline and files.

#[test]
fn references_must_be_of_the_right_kind_and_earlier() {
    let mut doc = block();
    construct(
        &mut doc,
        "construction_axis",
        json!({"type": "edge", "edge": edge(&side(RIGHT), &side(BACK))}),
    );
    for (definition, expected) in [
        (
            json!({"type": "offset", "plane": "F3", "distance": 1}),
            "Axis1 (F3) is a construction axis, not a plane or a planar face",
        ),
        (
            json!({"type": "offset", "plane": "F2", "distance": 1}),
            "Extrude1 (F2) is not construction geometry",
        ),
        (
            json!({"type": "offset", "plane": "x", "distance": 1}),
            "the origin X is not a plane or a planar face",
        ),
        (
            json!({"type": "offset", "plane": edge(&top(), &side(FRONT)), "distance": 1}),
            "is not a plane or a planar face",
        ),
        (
            json!({"type": "offset", "plane": "F9", "distance": 1}),
            "feature F9 does not exist",
        ),
        (
            json!({"type": "offset", "plane": {"body": "F1.b0", "face": "F1:end(r{c1})"}, "distance": 1}),
            "Sketch1 (F1) does not create bodies",
        ),
        (
            json!({"type": "offset", "plane": {"body": "F2.b0", "face": "F7:end(r{c1})"}, "distance": 1}),
            "face F7:end(r{c1}): feature F7 does not exist",
        ),
    ] {
        let error = command_error(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "construction_plane", "definition": definition}}),
        );
        assert!(error.contains(expected), "{error}");
    }
    for (reference, expected) in [
        (json!("XY"), "invalid reference “XY”"),
        (
            json!({"body": "F2.b0"}),
            "body F2.b0 is not a plane or a planar face",
        ),
        (
            json!({"body": "F2.b0", "face": "F2:a", "vertex": "V{F2:a|F2:b|F2:c}"}),
            "names one \"face\", \"edge\" or \"vertex\"",
        ),
        (
            json!({"body": "F2.b0", "face": "F2:a", "edge": "y"}),
            "invalid name y",
        ),
        (json!(3), "invalid reference 3"),
    ] {
        let error = command_error(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "construction_plane",
                   "definition": {"type": "offset", "plane": reference, "distance": 1}}}),
        );
        assert!(error.contains(expected), "{error}");
    }

    // A plane on the axis's face cannot move before the extrude.
    construct(
        &mut doc,
        "construction_plane",
        json!({"type": "offset", "plane": face(&top()), "distance": 5}),
    );
    let error = command_error(
        &mut doc,
        json!({"cmd": "reorder_feature", "uid": "F4", "index": 1}),
    );
    assert!(error.contains("does not come before"), "{error}");
    // Deleting the extrude takes its construction geometry along.
    let error = command_error(&mut doc, json!({"cmd": "delete_feature", "uid": "F2"}));
    assert!(
        error.contains("Extrude1 is used by Axis1, Plane1"),
        "{error}"
    );
}

#[test]
fn failures_pass_to_the_datums_that_depend_on_them() {
    let mut doc = block();
    construct(
        &mut doc,
        "construction_plane",
        json!({"type": "offset", "plane": face(&top()), "distance": 5}),
    );
    construct(
        &mut doc,
        "construction_axis",
        json!({"type": "two_planes", "plane1": "F3", "plane2": "xz"}),
    );
    let suppressed = command(&mut doc, json!({"cmd": "suppress_feature", "uid": "F2"}));
    assert!(
        suppressed["error"]
            .as_str()
            .unwrap()
            .contains("body F2.b0 (from Extrude1) does not exist"),
        "{suppressed}"
    );
    let timeline = query(&doc, json!({"query": "timeline"}));
    assert_eq!(timeline["features"][3]["error"], "Plane1 has no result");
    assert_eq!(query(&doc, json!({"query": "datums"})), json!([]));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        query(&doc, json!({"query": "datums"}))
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn datum_queries_and_previews() {
    let mut doc = block();
    construct(
        &mut doc,
        "construction_point",
        json!({"type": "point", "point": vertex([&side(RIGHT), &side(BACK), &top()])}),
    );
    let datums = query(&doc, json!({"query": "datums", "origin": true}));
    let datums = datums.as_array().unwrap();
    assert_eq!(datums.len(), 8);
    assert_eq!(
        datums[1],
        json!({"uid": "xz", "name": "XZ", "type": "plane", "origin": [0.0, 0.0, 0.0],
               "normal": [0.0, 1.0, 0.0], "x_axis": [1.0, 0.0, 0.0], "y_axis": [0.0, 0.0, -1.0]})
    );
    assert_eq!(
        datums[7],
        json!({"uid": "F3", "name": "Point1", "type": "point", "point": [60.0, 40.0, 20.0]})
    );
    assert_eq!(
        query(&doc, json!({"query": "datum", "uid": "z"})),
        json!({"uid": "z", "name": "Z", "type": "axis", "origin": [0.0, 0.0, 0.0],
               "direction": [0.0, 0.0, 1.0]})
    );
    let error = doc
        .query(&json!({"query": "datum", "uid": "F2"}).to_string())
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "Extrude1 (F2) has no datum at the timeline marker"
    );

    let preview: Value = serde_json::from_str(
        &doc.preview(
            &json!({"cmd": "add_feature", "def": {"type": "construction_axis",
                    "definition": {"type": "two_points", "point1": "origin", "point2": "F3"}}})
            .to_string(),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(preview["status"], "ok");
    assert_eq!(preview["datum"]["type"], "axis");
    assert_near(
        &preview["datum"]["direction"],
        unit([60.0, 40.0, 20.0]).unwrap(),
    );
    let text = doc
        .analysis(&json!({"query": "datums"}).to_string(), false)
        .unwrap();
    assert_eq!(text, "Point1 (F3): point at [60.000, 40.000, 20.000]\n");
}

#[test]
fn construction_features_round_trip_through_files() {
    let mut doc = block();
    construct(
        &mut doc,
        "construction_plane",
        json!({"type": "offset", "plane": face(&top()), "distance": 5}),
    );
    construct(
        &mut doc,
        "construction_axis",
        json!({"type": "edge", "edge": edge(&side(RIGHT), &side(BACK))}),
    );
    construct(
        &mut doc,
        "construction_point",
        json!({"type": "along_path", "path": {"body": "F2.b0",
               "edges": [edge(&top(), &side(FRONT))["edge"]]}, "distance": 0.5, "physical": false}),
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["features"][2],
        json!({"uid": "F3", "name": "Plane1", "type": "construction_plane",
               "definition": {"type": "offset", "plane": face(&top()), "distance": "d4"}})
    );
    assert_eq!(file["features"][4]["definition"]["distance"], "d5");
    assert!(file["features"][4]["definition"].get("physical").is_none());
    let mut loaded = Document::from_json(&saved, GeoKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(
        query(&loaded, json!({"query": "datums"})),
        query(&doc, json!({"query": "datums"}))
    );
    let edited = command(
        &mut loaded,
        json!({"cmd": "edit_feature", "uid": "F3", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 7}}}),
    );
    assert_eq!(edited["parameters"], json!([]), "keeps its own d4");
    assert_near(
        &query(&loaded, json!({"query": "datum", "uid": "F3"}))["origin"],
        [0.0, 0.0, 7.0],
    );
}

// Body attributes and physical properties.

#[test]
fn body_attributes_are_commands_with_undo_and_saved() {
    let mut doc = block();
    let bodies = query(&doc, json!({"query": "bodies"}));
    assert_eq!(
        bodies,
        json!([{"uid": "F2.b0", "name": "Body1", "kind": "solid"}])
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": "F2.b0", "visible": false}),
    );
    assert_eq!(doc.undo_label(), Some("Hide Body1"));
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F2.b0", "material": "aluminum"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "paint_red"}),
    );
    // The appearance was set by hand: not the material's (mitcad#640).
    assert_eq!(
        query(&doc, json!({"query": "bodies"})),
        json!([{"uid": "F2.b0", "name": "Body1", "kind": "solid", "visible": false, "material": "aluminum",
                "appearance": "paint_red", "appearance_set_by_hand": true}])
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["bodies"],
        json!([{"uid": "F2.b0", "name": "Body1", "visible": false, "material": "aluminum",
                "appearance": "paint_red"}])
    );
    let mut loaded = Document::from_json(&saved, GeoKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.to_json(), saved);

    // An unchanged value is no undo step; undo restores the attributes.
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": "F2.b0", "visible": false}),
    );
    assert_eq!(doc.undo_label(), Some("Set Appearance of Body1"));
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        query(&doc, json!({"query": "bodies"})),
        json!([{"uid": "F2.b0", "name": "Body1", "kind": "solid", "visible": false}])
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": "F2.b0", "visible": true}),
    );
    assert_eq!(doc.undo_label(), Some("Show Body1"));
    assert_eq!(doc.to_json(), block().to_json());

    for (command_json, expected) in [
        (
            json!({"cmd": "set_body_material", "uid": "F2.b0", "material": "cheese"}),
            "unknown material cheese (known: steel,",
        ),
        (
            json!({"cmd": "set_body_visible", "uid": "F2.b1", "visible": false}),
            "body F2.b1 does not exist at the timeline marker",
        ),
        (
            json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": " "}),
            "the appearance id is empty",
        ),
    ] {
        let error = command_error(&mut doc, command_json);
        assert!(error.contains(expected), "{error}");
    }
    let bad = saved.replace("\"aluminum\"", "\"cheese\"");
    let error = Document::from_json(&bad, GeoKernel::default())
        .err()
        .unwrap()
        .to_string();
    assert!(
        error.contains("bodies[0]: unknown material cheese"),
        "{error}"
    );
}

#[test]
fn physical_properties_use_materials_and_densities() {
    let mut doc = block();
    // No material anywhere (mitcad#1817): no density, no mass, never
    // steel unasked; its volume and center all the same.
    let none = query(&doc, json!({"query": "properties"}));
    let body = &none["bodies"][0];
    assert_eq!(body["material"], Value::Null);
    assert_eq!(body["no_material"], true);
    assert_eq!(body.get("density"), None, "{none}");
    assert_eq!(body.get("mass"), None, "{none}");
    assert_eq!(body["volume"], 48000.0);
    assert_near(&body["center_of_mass"], [30.0, 20.0, 10.0]);
    assert_eq!(none["total"].get("mass"), None, "{none}");
    assert_eq!(none["total"]["no_material"], 1);
    let text = doc
        .analysis(&json!({"query": "properties"}).to_string(), false)
        .unwrap();
    assert!(
        text.starts_with("Body1 (F2.b0): no material\n    no mass, volume 48000.000 mm3"),
        "{text}"
    );
    assert!(
        text.ends_with("Total: volume 48000.000 mm3, no mass: 1 without a material\n"),
        "{text}"
    );
    // Steel as the design's default material.
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": "steel"}),
    );
    let steel = query(&doc, json!({"query": "properties"}));
    let body = &steel["bodies"][0];
    assert_eq!(body["material"], "steel");
    assert_eq!(body["density"], 7.85);
    assert_eq!(body["volume"], 48000.0);
    assert!((body["mass"].as_f64().unwrap() - 0.3768).abs() < 1e-12);
    assert_near(&body["center_of_mass"], [30.0, 20.0, 10.0]);
    assert_eq!(steel["total"]["mass"], body["mass"]);
    let text = doc
        .analysis(&json!({"query": "properties"}).to_string(), false)
        .unwrap();
    assert!(
        text.starts_with("Body1 (F2.b0): Steel, density 7.85 g/cm3\n"),
        "{text}"
    );
    assert!(
        text.contains("    mass 0.376800 kg, volume 48000.000 mm3"),
        "{text}"
    );
    assert!(text.ends_with("Total: mass 0.376800 kg, volume 48000.000 mm3, center of mass [30.000, 20.000, 10.000]\n"), "{text}");

    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F2.b0", "material": "aluminum"}),
    );
    let aluminum = query(&doc, json!({"query": "properties", "density": 1.0}));
    assert_eq!(aluminum["bodies"][0]["material"], "aluminum");
    assert!((aluminum["bodies"][0]["mass"].as_f64().unwrap() - 0.1296).abs() < 1e-12);
    let custom = query(
        &doc,
        json!({"query": "properties", "bodies": ["F2.b0"], "densities": {"F2.b0": 1.0}}),
    );
    assert_eq!(custom["bodies"][0]["material"], Value::Null);
    assert!((custom["bodies"][0]["mass"].as_f64().unwrap() - 0.048).abs() < 1e-12);
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F2.b0", "material": null}),
    );
    // No material anywhere again: `density` stands for one.
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": null}),
    );
    let water = query(&doc, json!({"query": "properties", "density": 1.0}));
    assert_eq!(water["bodies"][0]["material"], Value::Null);
    assert_eq!(water["bodies"][0]["density"], 1.0);

    let error = doc
        .query(&json!({"query": "properties", "density": 0}).to_string())
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "the density must be greater than zero, got 0"
    );
    let error = doc
        .query(&json!({"query": "properties", "bodies": ["F9.b0"]}).to_string())
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "body F9.b0 does not exist at the timeline marker"
    );
}

#[test]
fn kernels_without_analysis_report_it() {
    let doc = {
        let mut doc = Document::new(MockKernel::default());
        doc.command(
            &json!([{"cmd": "sketch.create"},
                    {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 6, "height": 4},
                    {"cmd": "add_feature", "def": {"type": "extrude",
                     "profiles": [{"sketch": "F1", "region": REGION}],
                     "extent": {"type": "distance", "distance": 2}, "operation": "new_body"}}])
            .to_string(),
        )
        .unwrap();
        doc
    };
    for (query, expected) in [
        (
            json!({"query": "properties"}),
            "Body1: the geometry kernel does not support physical properties",
        ),
        (
            json!({"query": "measure", "a": {"body": "F2.b0"}}),
            "F2.b0: the geometry kernel does not support measurement",
        ),
        (
            json!({"query": "measure", "a": {"datum": "xy"}}),
            "XY: the geometry kernel does not support datum display",
        ),
        (
            json!({"query": "interference"}),
            "interference: the geometry kernel does not support interference",
        ),
        (
            json!({"query": "section", "plane": "xy"}),
            "Body1: the geometry kernel does not support sections",
        ),
        (
            json!({"query": "section", "plane": {"origin": [0, 0, 1], "normal": [0, 0, 0]}}),
            "the plane's normal is zero",
        ),
        (
            json!({"query": "compare_step", "file": "x.step"}),
            "x.step: the geometry kernel does not support comparison with STEP files",
        ),
        (
            json!({"query": "measure", "a": {"body": "F2.b0", "datum": "xy"}}),
            "a selection is",
        ),
        (
            json!({"query": "section", "plane": {"body": "F2.b0", "face": "F2:side(c1[c4,c2])"}}),
            "the geometry kernel does not support face geometry",
        ),
    ] {
        let error = doc.query(&query.to_string()).unwrap_err().to_string();
        assert!(error.contains(expected), "{query}: {error}");
    }
}

#[test]
fn scripts_check_query_answers() {
    let mut doc = block();
    let script = json!([
        {"cmd": "add_feature", "def": {"type": "construction_plane",
         "definition": {"type": "offset", "plane": "xy", "distance": 4}}},
        {"expect": {"query": {"query": "datum", "uid": "F3"},
                    "result": {"type": "plane", "origin": [0, 0, 4.000001]}}},
        {"expect": {"query": {"query": "datums"}, "result": [{"name": "Plane1"}]}},
    ]);
    doc.run_script(&script.to_string()).unwrap();
    for (expectation, expected) in [
        (
            json!({"query": {"query": "datum", "uid": "F3"}, "result": {"origin": [0, 0, 5]}}),
            "expected origin[2] = 5, got 4 in the answer to",
        ),
        (
            json!({"query": {"query": "datum", "uid": "F3"}, "result": {"radius": 5}}),
            "expected radius (missing)",
        ),
        (
            json!({"query": {"query": "datums"}, "result": []}),
            "expected the answer with 0 items, got 1",
        ),
        (
            json!({"query": {"query": "datum", "uid": "F3"}, "result": {"type": "axis"}}),
            "expected type = \"axis\", got \"plane\"",
        ),
    ] {
        let error = doc
            .run_script(&json!([{"expect": expectation}]).to_string())
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn a_planar_face_is_its_whole_plane_for_a_point_off_it() {
    let mut doc = block();
    // A point beside the top face: the axis goes through its projection
    // onto the face's plane, along the outward normal.
    let beside = axis(
        &mut doc,
        json!({"type": "perpendicular_at_point", "face": face(&top()),
               "point": {"point": [-30.0, 20.0, 5.0]}}),
    );
    assert_near(&beside["origin"], [-30.0, 20.0, 20.0]);
    assert_near(&beside["direction"], [0.0, 0.0, 1.0]);
}

#[test]
fn an_axis_is_normal_to_a_plane_at_a_point() {
    // A plane stands for a planar face (an imported profile is the plane
    // of its sketch): through the point's projection, along the normal.
    let mut doc = block();
    let through = axis(
        &mut doc,
        json!({"type": "normal_to_face_at_point", "face": "xy",
               "point": {"point": [10.0, 20.0, 5.0]}}),
    );
    assert_near(&through["origin"], [10.0, 20.0, 5.0]);
    assert_near(&through["direction"], [0.0, 0.0, 1.0]);
    let fixed = axis(
        &mut doc,
        json!({"type": "normal_to_face_at_point",
               "face": {"origin": [0.0, 0.0, 3.0], "normal": [1.0, 0.0, 0.0]},
               "point": {"point": [10.0, 20.0, 5.0]}}),
    );
    assert_near(&fixed["direction"], [1.0, 0.0, 0.0]);
    // Axis Perpendicular at Point takes a plane too (mitcad#2282): through
    // the point's projection onto it, along its normal.
    let on_origin = axis(
        &mut doc,
        json!({"type": "perpendicular_at_point", "face": "xy",
               "point": {"point": [10.0, 20.0, 5.0]}}),
    );
    assert_near(&on_origin["origin"], [10.0, 20.0, 0.0]);
    assert_near(&on_origin["direction"], [0.0, 0.0, 1.0]);
    let raised = construct(
        &mut doc,
        "construction_plane",
        json!({"type": "offset", "plane": "xy", "distance": 10}),
    );
    let on_construction = axis(
        &mut doc,
        json!({"type": "perpendicular_at_point", "face": raised,
               "point": {"point": [10.0, 20.0, 5.0]}}),
    );
    assert_near(&on_construction["origin"], [10.0, 20.0, 10.0]);
    assert_near(&on_construction["direction"], [0.0, 0.0, 1.0]);
    let on_fixed = axis(
        &mut doc,
        json!({"type": "perpendicular_at_point",
               "face": {"origin": [0.0, 0.0, 3.0], "normal": [1.0, 0.0, 0.0]},
               "point": {"point": [10.0, 20.0, 5.0]}}),
    );
    assert_near(&on_fixed["origin"], [0.0, 20.0, 5.0]);
    assert_near(&on_fixed["direction"], [1.0, 0.0, 0.0]);
    // A point is still no face.
    let error = command_error(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_axis", "definition":
               {"type": "perpendicular_at_point", "face": "origin",
                "point": {"point": [10.0, 20.0, 5.0]}}}}),
    );
    assert!(error.contains("a face or a plane"), "{error}");
}

#[test]
fn a_plane_tangent_at_a_point_of_a_construction_plane_is_that_plane() {
    // mitcad#2282: a plane stands for a planar face; the tangent plane lies
    // on it through the point's projection, facing along its normal, and
    // the offset moves it along that normal.
    let mut doc = block();
    let raised = construct(
        &mut doc,
        "construction_plane",
        json!({"type": "offset", "plane": "xy", "distance": 10}),
    );
    let near = json!({"point": [10.0, 20.0, 5.0]});
    let touching = plane(
        &mut doc,
        json!({"type": "tangent_at_point", "face": raised, "point": near}),
    );
    assert_near(&touching["origin"], [10.0, 20.0, 10.0]);
    assert_near(&touching["normal"], [0.0, 0.0, 1.0]);
    let moved = plane(
        &mut doc,
        json!({"type": "tangent_at_point", "face": raised, "point": near, "offset": 2.5}),
    );
    assert_near(&moved["origin"], [10.0, 20.0, 12.5]);
    assert_near(&moved["normal"], [0.0, 0.0, 1.0]);
    // An origin plane the same way.
    let on_origin = plane(
        &mut doc,
        json!({"type": "tangent_at_point", "face": "yz", "point": {"point": [7.0, 3.0, 4.0]}}),
    );
    assert_near(&on_origin["origin"], [0.0, 3.0, 4.0]);
    assert_near(&on_origin["normal"], [1.0, 0.0, 0.0]);
}

#[test]
fn a_plane_perpendicular_at_a_point_of_a_construction_plane_contains_its_normal() {
    // mitcad#2282: through the point's projection onto the plane, with the
    // plane's normal as y; angle 0 is X, the first origin axis across it.
    let mut doc = block();
    let raised = construct(
        &mut doc,
        "construction_plane",
        json!({"type": "offset", "plane": "xy", "distance": 10}),
    );
    let upright = plane(
        &mut doc,
        json!({"type": "perpendicular_at_point", "face": raised,
               "point": {"point": [10.0, 20.0, 5.0]}}),
    );
    assert_near(&upright["origin"], [10.0, 20.0, 10.0]);
    assert_near(&upright["x_axis"], [1.0, 0.0, 0.0]);
    assert_near(&upright["y_axis"], [0.0, 0.0, 1.0]);
    assert_near(&upright["normal"], [0.0, -1.0, 0.0]);
    // Turned a quarter about the plane's normal.
    let turned = plane(
        &mut doc,
        json!({"type": "perpendicular_at_point", "face": raised,
               "point": {"point": [10.0, 20.0, 5.0]}, "angle": std::f64::consts::FRAC_PI_2}),
    );
    assert_near(&turned["origin"], [10.0, 20.0, 10.0]);
    assert_near(&turned["y_axis"], [0.0, 0.0, 1.0]);
    assert_near(&turned["x_axis"], [0.0, 1.0, 0.0]);
}

#[test]
fn planes_along_a_path_of_several_sketch_curves() {
    // The block's rectangle: c1 (0,0)-(60,0) and c2 (60,0)-(60,40), joined
    // end to end, run from the free end of c1.
    let mut doc = block();
    let path = json!({"sketch": "F1", "curves": ["c1", "c2"]});
    let half = plane(
        &mut doc,
        json!({"type": "along_path", "path": path, "distance": 0.5}),
    );
    assert_near(&half["origin"], [50.0, 0.0, 0.0]);
    assert_near(&half["normal"], [1.0, 0.0, 0.0]);
    // Past the corner, on the second curve.
    let second = plane(
        &mut doc,
        json!({"type": "along_path", "path": path, "distance": 70, "physical": true}),
    );
    assert_near(&second["origin"], [60.0, 10.0, 0.0]);
    assert_near(&second["normal"], [0.0, 1.0, 0.0]);
    // On the corner itself: the first curve's end tangent.
    let corner = plane(
        &mut doc,
        json!({"type": "along_path", "path": path, "distance": 60, "physical": true}),
    );
    assert_near(&corner["origin"], [60.0, 0.0, 0.0]);
    assert_near(&corner["normal"], [1.0, 0.0, 0.0]);
    // The curves are listed in the order the path starts from.
    let reversed = plane(
        &mut doc,
        json!({"type": "along_path",
               "path": {"sketch": "F1", "curves": ["c2", "c1"]},
               "distance": 10, "physical": true}),
    );
    assert_near(&reversed["origin"], [60.0, 30.0, 0.0]);
    assert_near(&reversed["normal"], [0.0, -1.0, 0.0]);
    let near = plane(
        &mut doc,
        json!({"type": "normal_at_point", "path": path, "point": {"point": [61.0, 25.0, 3.0]}}),
    );
    assert_near(&near["origin"], [60.0, 25.0, 0.0]);
    // One curve is not a path of several, and a point is no curve.
    let error = command_error(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane", "definition":
               {"type": "along_path", "path": {"sketch": "F1", "curves": ["c1"]},
                "distance": 0.5}}}),
    );
    assert!(error.contains("at least two"), "{error}");
}

#[test]
fn a_plane_between_faces_of_components_is_made_where_the_design_places_them() {
    // A block (60 x 40 x 20) in a component placed 5 mm up: its top face is
    // at z = 25 in the design. A plane in the root halfway between that face
    // and the root's XY plane is at z = 12.5, not 10 as the face's own
    // coordinates would give (mitcad#196).
    let mut doc = Document::new(GeoKernel::default());
    let (part, _) = doc
        .create_component(Some("Part"), Transform::translation([0.0, 0.0, 5.0]), true)
        .unwrap();
    command(
        &mut doc,
        json!([{"cmd": "sketch.create"},
               {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
               {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F1", "region": REGION}],
                "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}]),
    );
    doc.activate_component(mitcad_model::ids::ComponentUid::ROOT)
        .unwrap();
    let definition = json!({"type": "midplane", "plane1": face(&top()), "plane2": "xy"});
    let occurrence = doc.assembly().occurrences_of(part).next().unwrap().uid;
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": definition,
               "links": {"F2.b0": {"source": occurrence.to_string()}}}}),
    );
    let uid = added["uid"].as_str().unwrap().to_owned();
    let feature = query(&doc, json!({"query": "feature", "uid": uid}));
    assert_eq!(feature["status"], "ok", "{feature}");
    let datum = query(&doc, json!({"query": "datum", "uid": uid}));
    let z = datum["origin"][2].as_f64().unwrap();
    assert!((z - 12.5).abs() < 1e-9, "{datum}");
    assert_near(&datum["normal"], [0.0, 0.0, 1.0]);
    // The link is kept in the definition.
    assert_eq!(
        feature["def"]["links"]["F2.b0"]["source"],
        json!(occurrence.to_string())
    );
    // Without it the face of the other component is not in reach.
    let (_, plain) = add_construction(&mut doc, "construction_plane", &definition);
    assert_ne!(plain["status"], "ok", "{plain}");
    // Moving the component moves the plane (it follows the placement).
    doc.set_occurrence_transform(occurrence, Transform::translation([0.0, 0.0, 15.0]), false)
        .unwrap();
    let moved = query(&doc, json!({"query": "datum", "uid": uid}));
    assert!(
        (moved["origin"][2].as_f64().unwrap() - 17.5).abs() < 1e-9,
        "{moved}"
    );
}

#[test]
fn datums_in_the_active_component_take_geometry_of_a_turned_occurrence_by_links() {
    // Motor (O1): the block (60 x 40 x 20, F2.b0) turned 90 degrees about Z
    // and moved by (100, 0, 0). Frame (O2), active: turned 90 degrees about
    // X and moved by (0, 50, 0). A plane, an axis and a point of Frame on
    // Motor's geometry, linked from O1 to O2, lie where the design places
    // Motor, in Frame's coordinates, and follow when Motor:1 moves
    // (mitcad#1029). Frame's coordinates of a design point q: Rx90⁻¹(q -
    // (0, 50, 0)), (x, y, z) -> (x, z, -y).
    let quarter = std::f64::consts::FRAC_PI_2;
    let motor_at = |offset: [f64; 3]| {
        Transform::translation(offset)
            .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], quarter).unwrap())
    };
    let frame_at = Transform::translation([0.0, 50.0, 0.0])
        .after(&Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], quarter).unwrap());
    let mut doc = Document::new(GeoKernel::default());
    let (_, motor) = doc
        .create_component(Some("Motor"), motor_at([100.0, 0.0, 0.0]), true)
        .unwrap();
    command(
        &mut doc,
        json!([{"cmd": "sketch.create"},
               {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
               {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F1", "region": REGION}],
                "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}]),
    );
    doc.activate_component(mitcad_model::ids::ComponentUid::ROOT)
        .unwrap();
    let (frame, placed) = doc.create_component(Some("Frame"), frame_at, true).unwrap();
    let links = json!({"F2.b0": {"source": motor.to_string(), "target": placed.to_string()}});
    let add = |doc: &mut Document<GeoKernel>, kind: &str, definition: Value| {
        let added = command(
            doc,
            json!({"cmd": "add_feature", "def": {"type": kind, "definition": definition,
                   "links": links}}),
        );
        let uid = added["uid"].as_str().unwrap().to_owned();
        let feature = query(doc, json!({"query": "feature", "uid": uid}));
        assert_eq!(feature["status"], "ok", "{kind}: {feature}");
        assert_eq!(feature["component"], json!(frame.to_string()), "{feature}");
        assert_eq!(feature["def"]["links"], links, "the link is kept");
        uid
    };
    // 10 mm above the top face: z = 30 in the design, y = 30 in Frame (the
    // test kernel gives a face's plane at its point nearest to the origin of
    // the coordinates it is read in: Frame's (0, 30, 0)).
    let plane_uid = add(
        &mut doc,
        "construction_plane",
        json!({"type": "offset", "plane": face(&top()), "distance": 10}),
    );
    // The vertical edge at Motor's (60, 40): (60, 60) in the design.
    let axis_uid = add(
        &mut doc,
        "construction_axis",
        json!({"type": "edge", "edge": edge(&side(RIGHT), &side(BACK))}),
    );
    // The corner at Motor's origin: (100, 0, 0) in the design.
    let point_uid = add(
        &mut doc,
        "construction_point",
        json!({"type": "point", "point": vertex([&side(LEFT), &side(FRONT), &bottom()])}),
    );
    let datum =
        |doc: &Document<GeoKernel>, uid: &str| query(doc, json!({"query": "datum", "uid": uid}));
    let plane = datum(&doc, &plane_uid);
    assert_near(&plane["origin"], [0.0, 30.0, 0.0]);
    assert_near(&plane["normal"], [0.0, 1.0, 0.0]);
    let axis = datum(&doc, &axis_uid);
    assert_near(&axis["origin"], [60.0, 0.0, -10.0]);
    assert_near(&axis["direction"], [0.0, 1.0, 0.0]);
    let point = datum(&doc, &point_uid);
    assert_near(&point["point"], [100.0, 0.0, 50.0]);
    // Without its link an axis does not reach Motor's edge.
    let (_, plain) = add_construction(
        &mut doc,
        "construction_axis",
        &json!({"type": "edge", "edge": edge(&side(RIGHT), &side(BACK))}),
    );
    assert_ne!(plain["status"], "ok", "{plain}");
    // Motor:1 15 mm up: all three follow, 15 mm along Frame's y.
    doc.set_occurrence_transform(motor, motor_at([100.0, 0.0, 15.0]), false)
        .unwrap();
    let plane = datum(&doc, &plane_uid);
    assert_near(&plane["origin"], [0.0, 45.0, 0.0]);
    assert_near(&plane["normal"], [0.0, 1.0, 0.0]);
    let axis = datum(&doc, &axis_uid);
    assert_near(&axis["origin"], [60.0, 15.0, -10.0]);
    assert_near(&axis["direction"], [0.0, 1.0, 0.0]);
    let point = datum(&doc, &point_uid);
    assert_near(&point["point"], [100.0, 15.0, 50.0]);
}

#[test]
fn datums_in_the_active_component_take_datums_of_a_turned_occurrence_by_links() {
    // Motor (O1) turned 90 degrees about Z and moved by (100, 0, 0), with a
    // plane 20 mm above its xy, an axis along its y through (10, 0, 0) and
    // a point at (10, 20, 30). Frame (O2), active: turned 90 degrees about
    // X and moved by (0, 50, 0). A plane, an axis and a point of Frame on
    // Motor's datums, linked from O1 to O2 (`datum_links`), lie where the
    // design places Motor's datums, in Frame's coordinates, and follow when
    // Motor:1 moves (mitcad#1035). Frame's coordinates of a design point q:
    // (x, y, z) of q - (0, 50, 0) -> (x, z, -y).
    let quarter = std::f64::consts::FRAC_PI_2;
    let motor_at = |offset: [f64; 3]| {
        Transform::translation(offset)
            .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], quarter).unwrap())
    };
    let frame_at = Transform::translation([0.0, 50.0, 0.0])
        .after(&Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], quarter).unwrap());
    let mut doc = Document::new(GeoKernel::default());
    let (_, motor) = doc
        .create_component(Some("Motor"), motor_at([100.0, 0.0, 0.0]), true)
        .unwrap();
    let motor_plane = construct(
        &mut doc,
        "construction_plane",
        json!({"type": "offset", "plane": "xy", "distance": 20}),
    );
    let motor_axis = construct(
        &mut doc,
        "construction_axis",
        json!({"type": "fixed", "origin": [10, 0, 0], "direction": [0, 1, 0]}),
    );
    let motor_point = construct(
        &mut doc,
        "construction_point",
        json!({"type": "fixed", "point": [10, 20, 30]}),
    );
    doc.activate_component(mitcad_model::ids::ComponentUid::ROOT)
        .unwrap();
    let (frame, placed) = doc.create_component(Some("Frame"), frame_at, true).unwrap();
    let link = json!({"source": motor.to_string(), "target": placed.to_string()});
    let add = |doc: &mut Document<GeoKernel>, kind: &str, definition: Value, datum: &str| {
        let datum_links = json!({datum: link});
        let added = command(
            doc,
            json!({"cmd": "add_feature", "def": {"type": kind, "definition": definition,
                   "datum_links": datum_links}}),
        );
        let uid = added["uid"].as_str().unwrap().to_owned();
        let feature = query(doc, json!({"query": "feature", "uid": uid}));
        assert_eq!(feature["status"], "ok", "{kind}: {feature}");
        assert_eq!(feature["component"], json!(frame.to_string()), "{feature}");
        assert_eq!(
            feature["def"]["datum_links"], datum_links,
            "the link is kept"
        );
        uid
    };
    // 10 mm above Motor's plane: z = 30 in the design, y = 30 in Frame.
    let plane_uid = add(
        &mut doc,
        "construction_plane",
        json!({"type": "offset", "plane": motor_plane, "distance": 10}),
        &motor_plane,
    );
    // Motor's axis: through (100, 10, 0) along -x in the design.
    let axis_uid = add(
        &mut doc,
        "construction_axis",
        json!({"type": "edge", "edge": motor_axis}),
        &motor_axis,
    );
    // Motor's point: (80, 10, 30) in the design.
    let point_uid = add(
        &mut doc,
        "construction_point",
        json!({"type": "point", "point": motor_point}),
        &motor_point,
    );
    let datum =
        |doc: &Document<GeoKernel>, uid: &str| query(doc, json!({"query": "datum", "uid": uid}));
    let plane = datum(&doc, &plane_uid);
    assert_near(&plane["origin"], [100.0, 30.0, 50.0]);
    assert_near(&plane["normal"], [0.0, 1.0, 0.0]);
    let axis = datum(&doc, &axis_uid);
    assert_near(&axis["origin"], [100.0, 0.0, 40.0]);
    assert_near(&axis["direction"], [-1.0, 0.0, 0.0]);
    let point = datum(&doc, &point_uid);
    assert_near(&point["point"], [80.0, 30.0, 40.0]);
    // Without its link Motor's plane, made in Motor's coordinates, is
    // refused (F6).
    let unlinked = command_error(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": motor_plane, "distance": 10}}}),
    );
    assert!(
        unlinked.contains("a feature of Frame cannot use it"),
        "{unlinked}"
    );
    // A link from an occurrence of another component than the datum's is
    // refused too.
    let own = json!({"source": placed.to_string(), "target": placed.to_string()});
    let wrong = json!({motor_plane.clone(): own});
    let refused = command_error(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": motor_plane, "distance": 10},
               "datum_links": wrong}}),
    );
    assert!(refused.contains("where the link"), "{refused}");
    // Motor:1 15 mm up: all three follow, 15 mm along Frame's y.
    doc.set_occurrence_transform(motor, motor_at([100.0, 0.0, 15.0]), false)
        .unwrap();
    let plane = datum(&doc, &plane_uid);
    assert_near(&plane["origin"], [100.0, 45.0, 50.0]);
    assert_near(&plane["normal"], [0.0, 1.0, 0.0]);
    let axis = datum(&doc, &axis_uid);
    assert_near(&axis["origin"], [100.0, 15.0, 40.0]);
    assert_near(&axis["direction"], [-1.0, 0.0, 0.0]);
    let point = datum(&doc, &point_uid);
    assert_near(&point["point"], [80.0, 45.0, 40.0]);
}

#[test]
fn datums_in_the_active_component_take_sketches_of_a_turned_occurrence_by_links() {
    // Motor (O1) turned 90 degrees about Z and moved by (100, 0, 0), with a
    // sketch on its xy: a line from (0, 0) to (60, 0) and a point at
    // (10, 20). Frame (O2), active: turned 90 degrees about X and moved by
    // (0, 50, 0). An axis along the line, a point at the sketch point and a
    // plane halfway along the line, made in Frame and linked to the sketch
    // from O1 to O2 (`datum_links` keyed by the sketch), lie where the
    // design places Motor's sketch, in Frame's coordinates, and follow when
    // Motor:1 moves (mitcad#1039). Motor's (x, y, z) is (100 - y, x, z) in
    // the design; Frame's coordinates of a design point q: (x, y, z) of
    // q - (0, 50, 0) -> (x, z, -y).
    let quarter = std::f64::consts::FRAC_PI_2;
    let motor_at = |offset: [f64; 3]| {
        Transform::translation(offset)
            .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], quarter).unwrap())
    };
    let frame_at = Transform::translation([0.0, 50.0, 0.0])
        .after(&Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], quarter).unwrap());
    let mut doc = Document::new(GeoKernel::default());
    let (_, motor) = doc
        .create_component(Some("Motor"), motor_at([100.0, 0.0, 0.0]), true)
        .unwrap();
    let created = command(&mut doc, json!({"cmd": "sketch.create"}));
    let sketch = created["uid"].as_str().unwrap().to_owned();
    let line = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch, "start": [0, 0], "end": [60, 0]}),
    );
    let line = line["made"][0].as_str().unwrap().to_owned();
    let point = command(
        &mut doc,
        json!({"cmd": "sketch.add_point", "sketch": sketch, "at": [10, 20]}),
    );
    let point = point["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|e| e.starts_with('p'))
        .unwrap_or_else(|| panic!("no point in {point}"))
        .to_owned();
    doc.activate_component(mitcad_model::ids::ComponentUid::ROOT)
        .unwrap();
    let (frame, placed) = doc.create_component(Some("Frame"), frame_at, true).unwrap();
    let datum_links =
        json!({sketch.clone(): {"source": motor.to_string(), "target": placed.to_string()}});
    let add = |doc: &mut Document<GeoKernel>, kind: &str, definition: Value| {
        let added = command(
            doc,
            json!({"cmd": "add_feature", "def": {"type": kind, "definition": definition,
                   "datum_links": datum_links}}),
        );
        let uid = added["uid"].as_str().unwrap().to_owned();
        let feature = query(doc, json!({"query": "feature", "uid": uid}));
        assert_eq!(feature["status"], "ok", "{kind}: {feature}");
        assert_eq!(feature["component"], json!(frame.to_string()), "{feature}");
        assert_eq!(
            feature["def"]["datum_links"], datum_links,
            "the link is kept"
        );
        uid
    };
    let on_line = json!({"sketch": sketch, "curve": line});
    // The line: (100, 0, 0) to (100, 60, 0) in the design.
    let axis_uid = add(
        &mut doc,
        "construction_axis",
        json!({"type": "edge", "edge": on_line}),
    );
    // The point: (80, 10, 0) in the design.
    let point_uid = add(
        &mut doc,
        "construction_point",
        json!({"type": "point", "point": {"sketch": sketch, "point": point}}),
    );
    // Halfway along the line: (100, 30, 0) in the design, across +y.
    let plane_uid = add(
        &mut doc,
        "construction_plane",
        json!({"type": "along_path", "path": on_line, "distance": 0.5}),
    );
    let datum =
        |doc: &Document<GeoKernel>, uid: &str| query(doc, json!({"query": "datum", "uid": uid}));
    let axis = datum(&doc, &axis_uid);
    assert_near(&axis["origin"], [100.0, 0.0, 50.0]);
    assert_near(&axis["direction"], [0.0, 0.0, -1.0]);
    let at = datum(&doc, &point_uid);
    assert_near(&at["point"], [80.0, 0.0, 40.0]);
    let plane = datum(&doc, &plane_uid);
    assert_near(&plane["origin"], [100.0, 0.0, 20.0]);
    assert_near(&plane["normal"], [0.0, 0.0, -1.0]);
    // Without its link Motor's sketch, made in Motor's coordinates, is
    // refused (F6).
    let unlinked = command_error(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_axis",
               "definition": {"type": "edge", "edge": on_line}}}),
    );
    assert!(
        unlinked.contains("a feature of Frame cannot use it"),
        "{unlinked}"
    );
    // A link from an occurrence of another component than the sketch's is
    // refused too.
    let wrong =
        json!({sketch.clone(): {"source": placed.to_string(), "target": placed.to_string()}});
    let refused = command_error(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_axis",
               "definition": {"type": "edge", "edge": on_line},
               "datum_links": wrong}}),
    );
    assert!(refused.contains("where the link"), "{refused}");
    // Motor:1 15 mm up: all three follow, 15 mm along Frame's y.
    doc.set_occurrence_transform(motor, motor_at([100.0, 0.0, 15.0]), false)
        .unwrap();
    let axis = datum(&doc, &axis_uid);
    assert_near(&axis["origin"], [100.0, 15.0, 50.0]);
    assert_near(&axis["direction"], [0.0, 0.0, -1.0]);
    let at = datum(&doc, &point_uid);
    assert_near(&at["point"], [80.0, 15.0, 40.0]);
    let plane = datum(&doc, &plane_uid);
    assert_near(&plane["origin"], [100.0, 15.0, 20.0]);
    assert_near(&plane["normal"], [0.0, 0.0, -1.0]);
}

// Plane Perpendicular to Face at Point (mitcad#2111).

/// A perpendicular plane on the block's top at its corner (60, 40, 20).
fn upright(angle: Option<Value>) -> Value {
    let corner = vertex([&top(), &side(RIGHT), &side(BACK)]);
    let mut definition =
        json!({"type": "perpendicular_at_point", "face": face(&top()), "point": corner});
    if let Some(angle) = angle {
        definition["angle"] = angle;
    }
    definition
}

#[test]
fn planes_perpendicular_to_a_box_top_at_a_vertex_stand_upright_and_turn() {
    let mut doc = block();
    // Turned 0: along X, its y the top's normal, upright.
    let plain = plane(&mut doc, upright(None));
    assert_near(&plain["origin"], [60.0, 40.0, 20.0]);
    assert_near(&plain["x_axis"], [1.0, 0.0, 0.0]);
    assert_near(&plain["y_axis"], [0.0, 0.0, 1.0]);
    assert_near(&plain["normal"], [0.0, -1.0, 0.0]);
    let zero = plane(&mut doc, upright(Some(json!("0 deg"))));
    assert_near(&zero["normal"], [0.0, -1.0, 0.0]);
    // Turned 30 degrees about the top's normal, right-handed.
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let uid = construct(
        &mut doc,
        "construction_plane",
        upright(Some(json!("30 deg"))),
    );
    let turned = query(&doc, json!({"query": "datum", "uid": uid}));
    assert_near(&turned["origin"], [60.0, 40.0, 20.0]);
    assert_near(&turned["x_axis"], [cos, sin, 0.0]);
    assert_near(&turned["y_axis"], [0.0, 0.0, 1.0]);
    assert_near(&turned["normal"], [sin, -cos, 0.0]);
    // Flip turns the normal round.
    let flipped = flipped_plane(&mut doc, upright(None));
    assert_near(&flipped["normal"], [0.0, 1.0, 0.0]);

    // The box grows (the extrusion is d3): the plane follows the corner.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d3", "value": 25}),
    );
    let grown = query(&doc, json!({"query": "datum", "uid": uid}));
    assert_near(&grown["origin"], [60.0, 40.0, 25.0]);
    assert_near(&grown["normal"], [sin, -cos, 0.0]);

    // The angle is a parameter of its own: setting it turns the plane.
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let parameter = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid.as_str())
        .unwrap()["definition"]["angle"]
        .as_str()
        .expect("the angle's parameter")
        .to_owned();
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": parameter, "value": std::f64::consts::FRAC_PI_2}),
    );
    let quarter = query(&doc, json!({"query": "datum", "uid": uid}));
    assert_near(&quarter["x_axis"], [0.0, 1.0, 0.0]);
    assert_near(&quarter["normal"], [1.0, 0.0, 0.0]);

    // A reference sets angle 0: the front face's normal (-Y), square to
    // the top's normal already.
    let mut definition = upright(None);
    definition["reference"] = face(&side(FRONT));
    let from_front = plane(&mut doc, definition);
    assert_near(&from_front["x_axis"], [0.0, -1.0, 0.0]);
    assert_near(&from_front["normal"], [-1.0, 0.0, 0.0]);

    // At an edge's middle: the top's front edge, (30, 0, 25) now.
    let mut definition = upright(None);
    definition["point"] = edge(&top(), &side(FRONT));
    let at_middle = plane(&mut doc, definition);
    assert_near(&at_middle["origin"], [30.0, 0.0, 25.0]);
    assert_near(&at_middle["normal"], [0.0, -1.0, 0.0]);
}

#[test]
fn a_reference_along_the_face_normal_is_refused() {
    let mut doc = block();
    for reference in [json!("z"), json!("xy"), edge(&side(RIGHT), &side(BACK))] {
        let mut definition = upright(None);
        definition["reference"] = reference.clone();
        let error = failure(&mut doc, "construction_plane", definition);
        assert!(
            error.contains("is along the face's normal at the point"),
            "{reference}: {error}"
        );
    }
    // A point gives no direction.
    let mut definition = upright(None);
    definition["reference"] = json!("origin");
    let error = command_error(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane", "definition": definition}}),
    );
    assert!(error.contains("gives no direction"), "{error}");
}

#[test]
fn planes_perpendicular_to_a_cylinder_contain_the_radial_direction() {
    let mut doc = cylinder();
    let side = json!({"body": "F2.b0", "face": "F2:side(c1)"});
    let near = json!({"point": [20.0, 0.0, 5.0]});
    // Without a reference: X is along the normal there, so Y is angle 0.
    let across = plane(
        &mut doc,
        json!({"type": "perpendicular_at_point", "face": side, "point": near}),
    );
    assert_near(&across["origin"], [10.0, 0.0, 5.0]);
    assert_near(&across["y_axis"], [1.0, 0.0, 0.0]);
    assert_near(&across["x_axis"], [0.0, 1.0, 0.0]);
    assert_near(&across["normal"], [0.0, 0.0, -1.0]);
    // With the top's circular edge (along the cylinder's axis) as
    // reference: the plane through the axis.
    let rim = json!({"body": "F2.b0", "edge": EdgeName::new(
        "F2:end(r{c1})".parse().unwrap(), "F2:side(c1)".parse().unwrap()).to_string()});
    let through = plane(
        &mut doc,
        json!({"type": "perpendicular_at_point", "face": side, "point": near, "reference": rim}),
    );
    assert_near(&through["origin"], [10.0, 0.0, 5.0]);
    assert_near(&through["y_axis"], [1.0, 0.0, 0.0]);
    assert_near(&through["x_axis"], [0.0, 0.0, 1.0]);
    assert_near(&through["normal"], [0.0, 1.0, 0.0]);
    for on_axis in [[0.0, 0.0, 0.0], [0.0, 0.0, 40.0]] {
        assert!(plane_distance(&through, on_axis).abs() < 1e-9);
    }
    // The cylinder's own face as reference gives its axis too.
    let by_face = plane(
        &mut doc,
        json!({"type": "perpendicular_at_point", "face": side, "point": near, "reference": side}),
    );
    assert_near(&by_face["normal"], [0.0, 1.0, 0.0]);
}

#[test]
fn planes_perpendicular_to_a_sphere_pass_through_its_centre() {
    // A sphere of radius 10 about (0, 0, 20).
    let mut doc = round(GeoKernel {
        sphere: true,
        ..GeoKernel::default()
    });
    let ball = json!({"body": "F2.b0", "face": "F2:side(c1)"});
    let center = [0.0, 0.0, 20.0];
    // Beside it at +Y: X is angle 0, the plane the level one through the
    // centre.
    let level = plane(
        &mut doc,
        json!({"type": "perpendicular_at_point", "face": ball,
               "point": {"point": [0.0, 30.0, 20.0]}}),
    );
    assert_near(&level["origin"], [0.0, 10.0, 20.0]);
    assert_near(&level["y_axis"], [0.0, 1.0, 0.0]);
    assert_near(&level["normal"], [0.0, 0.0, 1.0]);
    assert!(plane_distance(&level, center).abs() < 1e-9);
    // Up and out along X: X projected square to the leaning normal.
    let h = std::f64::consts::FRAC_1_SQRT_2;
    let leaning = plane(
        &mut doc,
        json!({"type": "perpendicular_at_point", "face": ball,
               "point": {"point": [20.0, 0.0, 40.0]}}),
    );
    assert_near(&leaning["origin"], [10.0 * h, 0.0, 20.0 + 10.0 * h]);
    assert_near(&leaning["y_axis"], [h, 0.0, h]);
    assert_near(&leaning["x_axis"], [h, 0.0, -h]);
    assert_near(&leaning["normal"], [0.0, -1.0, 0.0]);
    assert!(plane_distance(&leaning, center).abs() < 1e-9);
}

#[test]
fn a_perpendicular_plane_without_angle_or_reference_is_saved_without_them() {
    let mut doc = block();
    construct(&mut doc, "construction_plane", upright(None));
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let made = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "construction_plane")
        .unwrap();
    assert!(made["definition"].get("angle").is_none(), "{made}");
    assert!(made["definition"].get("reference").is_none(), "{made}");
    let mut loaded = Document::from_json(&saved, GeoKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.to_json(), saved);
}

/// Point at the Average of Points (mitcad#3969): the centroid of the
/// points, whatever their order, following them; fewer than two points are
/// refused.
#[test]
fn a_point_at_the_average_of_points_follows_them() {
    let mut doc = block();
    let corner_uid = construct(
        &mut doc,
        "construction_point",
        json!({"type": "two_edges", "line1": edge(&top(), &side(FRONT)),
               "line2": edge(&side(LEFT), &side(FRONT))}),
    );
    let corner = query(&doc, json!({"query": "datum", "uid": corner_uid}));
    assert_near(&corner["point"], [0.0, 0.0, 20.0]);
    let average = point(
        &mut doc,
        json!({"type": "average", "points": [
            {"point": [6.0, 0.0, 0.0]}, "origin", corner_uid]}),
    );
    assert_near(&average["point"], [2.0, 0.0, 20.0 / 3.0]);
    let saved = doc.to_json();
    assert!(saved.contains("\"average\""), "{saved}");
    let mut loaded = Document::from_json(&saved, GeoKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.to_json(), saved);
    let error = command_error(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_point",
               "definition": {"type": "average", "points": ["origin"]}}}),
    );
    assert!(error.contains("two or more points"), "{error}");
}

/// Plane Lying Along Path (mitcad#3981): along a sketch's arch (a clamped
/// cubic spline, which a sketch's path now runs along) it holds the
/// tangent halfway along, stands square to the sketch and faces up, out of
/// the arch's clockwise turn; along a cylinder's top rim it faces out of
/// the material; a straight path is refused. Plane Normal to Line: through
/// the point, square to a face of revolution's or a circular edge's axis.
#[test]
fn a_plane_lying_along_a_path_faces_out_of_its_turn() {
    let mut doc = Document::new(GeoKernel::default());
    let at = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y]});
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            at("p1", 0.0, 0.0), at("p2", 0.0, 10.0), at("p3", 20.0, 10.0), at("p4", 20.0, 0.0),
            {"id": "c5", "type": "spline", "degree": 3, "control": ["p1", "p2", "p3", "p4"],
             "knots": [0, 0, 0, 0, 1, 1, 1, 1]},
            {"id": "c6", "type": "line", "start": "p1", "end": "p4"}]}}),
    );
    let arch = plane(
        &mut doc,
        json!({"type": "lying_along_path", "path": {"sketch": "F1", "curve": "c5"},
               "distance": 0.5}),
    );
    assert_near(&arch["origin"], [10.0, 7.5, 0.0]);
    assert_near(&arch["x_axis"], [1.0, 0.0, 0.0]);
    assert_near(&arch["normal"], [0.0, 1.0, 0.0]);
    // Plane Along Path runs along the spline too.
    let across = plane(
        &mut doc,
        json!({"type": "along_path", "path": {"sketch": "F1", "curve": "c5"},
               "distance": 0.5}),
    );
    assert_near(&across["origin"], [10.0, 7.5, 0.0]);
    assert_near(&across["normal"], [1.0, 0.0, 0.0]);
    let error = failure(
        &mut doc,
        "construction_plane",
        json!({"type": "lying_along_path", "path": {"sketch": "F1", "curve": "c6"},
               "distance": 0.5}),
    );
    assert!(error.contains("straight path"), "{error}");
    let saved = doc.to_json();
    assert!(saved.contains("\"lying_along_path\""), "{saved}");
    let mut loaded = Document::from_json(&saved, GeoKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.to_json(), saved);

    let mut doc = cylinder();
    let top_rim = json!({"body": "F2.b0", "edges": [EdgeName::new(
        "F2:end(r{c1})".parse().unwrap(), "F2:side(c1)".parse().unwrap()).to_string()]});
    let rim = plane(
        &mut doc,
        json!({"type": "lying_along_path", "path": top_rim, "distance": 0.25}),
    );
    assert_near(&rim["origin"], [0.0, 10.0, 40.0]);
    assert_near(&rim["x_axis"], [-1.0, 0.0, 0.0]);
    assert_near(&rim["normal"], [0.0, 1.0, 0.0]);
    for line in [
        json!({"body": "F2.b0", "face": "F2:side(c1)"}),
        json!({"body": "F2.b0", "edge": top_rim["edges"][0]}),
    ] {
        let square = plane(
            &mut doc,
            json!({"type": "normal_to_line", "line": line, "point": {"point": [3.0, 4.0, 6.0]}}),
        );
        assert_near(&square["origin"], [3.0, 4.0, 6.0]);
        let n: Vec3 = std::array::from_fn(|i| square["normal"][i].as_f64().unwrap());
        assert!((n[2].abs() - 1.0).abs() < 1e-9, "{square}");
    }
}

// Axis Parallel Through Point (mitcad#5563).

fn datum(doc: &Document<GeoKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "datum", "uid": uid}))
}

fn vec3(value: &Value) -> Vec3 {
    std::array::from_fn(|i| value[i].as_f64().expect("a number"))
}

#[test]
fn axes_parallel_to_a_line_through_a_point() {
    // The block x 0..60, y 0..40, z 0..20; F3 a construction point at its
    // top front left corner.
    let mut doc = block();
    let corner = point(
        &mut doc,
        json!({"type": "point", "point": vertex([&side(LEFT), &side(FRONT), &top()])}),
    );
    assert_eq!(corner["uid"], "F3");
    assert_near(&corner["point"], [0.0, 0.0, 20.0]);

    // Parallel to the block's back right edge (F4), through the
    // construction point (F5).
    let back_right = edge(&side(RIGHT), &side(BACK));
    let along_edge = axis(&mut doc, json!({"type": "edge", "edge": back_right}));
    assert_near(&along_edge["direction"], [0.0, 0.0, 1.0]);
    let beside_edge = axis(
        &mut doc,
        json!({"type": "parallel_through_point", "line": back_right, "point": "F3"}),
    );
    assert_eq!(beside_edge["uid"], "F5");
    assert_eq!(beside_edge["type"], "axis");
    assert_near(&beside_edge["origin"], [0.0, 0.0, 20.0]);
    assert_near(&beside_edge["direction"], [0.0, 0.0, 1.0]);

    // Parallel to the origin X axis, through the top back right vertex (F6).
    let beside_x = axis(
        &mut doc,
        json!({"type": "parallel_through_point", "line": "x",
               "point": vertex([&side(RIGHT), &side(BACK), &top()])}),
    );
    assert_near(&beside_x["origin"], [60.0, 40.0, 20.0]);
    assert_near(&beside_x["direction"], [1.0, 0.0, 0.0]);

    // Parallel to a construction axis (F7, the block's diagonal), through
    // the construction point (F8).
    let diagonal = axis(
        &mut doc,
        json!({"type": "two_points", "point1": vertex([&side(LEFT), &side(FRONT), &bottom()]),
               "point2": vertex([&side(RIGHT), &side(BACK), &top()])}),
    );
    assert_eq!(diagonal["uid"], "F7");
    let beside_diagonal = axis(
        &mut doc,
        json!({"type": "parallel_through_point", "line": "F7", "point": "F3"}),
    );
    assert_eq!(beside_diagonal["uid"], "F8");
    assert_near(&beside_diagonal["origin"], [0.0, 0.0, 20.0]);
    assert_near(
        &beside_diagonal["direction"],
        unit([60.0, 40.0, 20.0]).unwrap(),
    );

    // Parallel to a sketch line (the rectangle's front line), as Axis
    // Through Edge takes its direction, through the top back left vertex.
    let sketch_line = json!({"sketch": "F1", "curve": "c1"});
    let along_line = axis(&mut doc, json!({"type": "edge", "edge": sketch_line}));
    let beside_line = axis(
        &mut doc,
        json!({"type": "parallel_through_point", "line": sketch_line,
               "point": vertex([&side(BACK), &side(LEFT), &top()])}),
    );
    assert_near(&beside_line["origin"], [0.0, 40.0, 20.0]);
    assert_near(&beside_line["direction"], vec3(&along_line["direction"]));
    assert!(
        (vec3(&beside_line["direction"])[0].abs() - 1.0).abs() < 1e-9,
        "{beside_line}"
    );

    // A point on the line gives the same axis as Axis Through Edge.
    let on_edge = axis(
        &mut doc,
        json!({"type": "parallel_through_point", "line": back_right,
               "point": vertex([&side(RIGHT), &side(BACK), &bottom()])}),
    );
    assert_near(&on_edge["origin"], vec3(&along_edge["origin"]));
    assert_near(&on_edge["direction"], vec3(&along_edge["direction"]));

    // Flip reverses it as for the other axes.
    let flipped = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_axis", "flip": true,
               "definition": {"type": "parallel_through_point", "line": back_right, "point": "F3"}}}),
    );
    let flipped = datum(&doc, flipped["uid"].as_str().unwrap());
    assert_near(&flipped["origin"], [0.0, 0.0, 20.0]);
    assert_near(&flipped["direction"], [0.0, 0.0, -1.0]);

    // The block grows to 25 mm (d3): the point and the diagonal move, and
    // the axes stay parallel to their lines through their points.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d3", "value": 25}),
    );
    let moved = datum(&doc, "F8");
    assert_near(&moved["origin"], [0.0, 0.0, 25.0]);
    assert_near(&moved["direction"], unit([60.0, 40.0, 25.0]).unwrap());
    assert_near(
        &datum(&doc, "F7")["direction"],
        unit([60.0, 40.0, 25.0]).unwrap(),
    );
    assert_near(&datum(&doc, "F5")["origin"], [0.0, 0.0, 25.0]);
    assert_near(&datum(&doc, "F6")["origin"], [60.0, 40.0, 25.0]);

    // The point moved by an edit of its own: the axis follows it.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F3", "def": {"type": "construction_point",
               "definition": {"type": "point",
                              "point": vertex([&side(FRONT), &side(RIGHT), &bottom()])}}}),
    );
    let followed = datum(&doc, "F8");
    assert_near(&followed["origin"], [60.0, 0.0, 0.0]);
    assert_near(&followed["direction"], unit([60.0, 40.0, 25.0]).unwrap());

    // The point must be a point; the definition is saved and loaded as is.
    let error = command_error(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_axis",
               "definition": {"type": "parallel_through_point", "line": "x", "point": "xy"}}}),
    );
    assert!(error.contains("is not a point or a vertex"), "{error}");
    let saved = doc.to_json();
    assert!(saved.contains("\"parallel_through_point\""), "{saved}");
    let mut loaded = Document::from_json(&saved, GeoKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(
        query(&loaded, json!({"query": "datums"})),
        query(&doc, json!({"query": "datums"}))
    );
}
