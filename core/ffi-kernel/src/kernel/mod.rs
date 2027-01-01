// SPDX-License-Identifier: MIT
//! The model's [`Kernel`] implemented with the OCCT geometry library. One
//! CXX bridge per operation family, all sharing the opaque `Shape` type of
//! [`shape`], so work on different families touches different files. The
//! C++ halves are in `core/cpp/bridge/`.

pub mod boolean;
pub mod dressup;
pub mod exchange;
pub mod extrude;
pub mod profile;
pub mod query;
pub mod shape;
pub mod sketch_ref;
pub mod transform;

// Face operations (F2).
pub mod faceops;
// Construction geometry and analysis (F5).
pub mod analysis;
pub mod datum;
// Profile features (F1).
pub mod profile_feature;
// Sweeps, lofts, pipes, coils, ribs and webs (F3).
pub mod sweeps;
// Sketch text (P3).
pub mod text;
// The result store (P7d).
pub mod persist;
// Cancellation inside an operation (P7e).
pub mod cancel;
// Triangle meshes for 3D printing (3MF export, mitcad#13).
pub mod mesh;
// Shaded meshes of faces (USDZ export, mitcad#123).
pub mod face_mesh;
// Sheet material construction (mitcad#206).
pub mod sheet;
// The faces a run of features made, copied by a pattern.
pub mod face_copy;
// Tangent chains of edges and faces, for the hover (mitcad#290).
pub mod tangent_chain;
// Bodies from their boundaries and from triangles (the IFC import,
// mitcad#273).
pub mod boundary;
// Contacts of a new Extrude's tool (mitcad#289).
pub mod contact;
// BUILD: the face names of derived parts (mitcad#375).
pub mod build;
// Contact sets: bodies that stop each other while joints move (mitcad#454).
pub mod motion_contact;
// Emboss: profiles wrapped onto cylinders (mitcad#458).
pub mod emboss;
// Thin extrusions along chains of sketch curves (mitcad#463).
pub mod extrude_curves;
// Boundary Fill: the cells tool bodies enclose (mitcad#457).
pub mod boundary_fill;
// Patch, Stitch and Thicken: surface bodies filled, sewn and made solid
// (mitcad#456).
pub mod surfaces;
// Surface modelling, surface sweeps (mitcad#455).
pub mod surface_sweeps;
// Surface modelling: Offset Surface, Ruled Surface and Extend (mitcad#455).
pub mod surface_offsets;
// Surface modelling: Trim, Untrim, Unstitch and Reverse Normal (mitcad#455).
pub mod surface_edits;
// Plastic part features: the bands of lips and grooves (mitcad#459).
pub mod plastic;
// Surface modelling: Blend, Boundary, Match and Fair Surface (mitcad#455).
pub mod surface_fills;
// Drawings: views with hidden lines removed and round holes (mitcad#471).
pub mod drawing;
// Gears: toothed profiles swept along their axis or ruled to an apex
// (mitcad#472).
pub mod gear;
// Faces moved by a rigid motion (mitcad#343).
pub mod move_faces;
// A planar face of a body extruded as a profile (mitcad#535).
pub mod face_extrude;
// A planar face of a body revolved as a profile (mitcad#539).
pub mod face_revolve;
// Display meshes kept in the result store (mitcad#858).
pub mod display_mesh;
// C++ exceptions under bridge calls as errors, tested (mitcad#937).
pub mod exception_probe;
// A Fillet's or Chamfer's picked edges as polylines (mitcad#957).
pub mod input_edges;
// Dogbones: the relief cylinders at a body's inside corners (mitcad#1011).
pub mod dogbone;
// Topology counts for Physical Properties (mitcad#1095).
pub mod topology;
// Outlines of faces seen along a direction: Project of a curved face
// (mitcad#1265).
pub mod face_outline;
// The assembly structure of STEP files (mitcad#1274).
pub mod file_structure;
// Repeated parts: bodies equal up to a rigid motion (mitcad#1277).
pub mod repeated_parts;
// Intersection curves: two sketches' curves swept and crossed (mitcad#1405).
pub mod intersection_curve;
// Narrow gaps between bodies that touch: face pairs measured (mitcad#1672).
pub mod print_gaps;
// Form bodies: the patches of a control cage's limit surface sewn
// (mitcad#1757).
pub mod form;
// Fill Cavity: the empty spaces of a body below a cap plane (mitcad#1818).
pub mod fill_cavity;
// Press Pull continued Straight or Along the walls, tapered (mitcad#1850).
pub mod press_pull;
// STEP files of a design's component tree (mitcad#1915).
pub mod step_tree;
// Kernel calls given up by a Cancel or the time limit (mitcad#1917).
pub mod abandon;
// Flex: routes of flexible items, their solids and end ports (mitcad#1713).
pub mod flex;
// Flex drape: a Flex item let hang, its chain and its nodes (mitcad#1713).
pub mod flex_drape;
// Surface groups of faces for model_render's edges (mitcad#2148).
pub mod surface_groups;
// Point Cloud Deviation: closest points on a body's faces (mitcad#2240).
pub mod point_clouds;
// Minimum Radius: the largest curvature of each face (mitcad#2518).
pub mod min_radius;
// Sheet faces sampled for an approximate development (mitcad#2442).
pub mod sheet_grid;
// Continuity Analysis: the continuity across a body's edges (mitcad#2521).
pub mod edge_continuity;
// Surface quality analyses: curvature at a face mesh's vertices and the
// faces' iso curves (mitcad#2517).
pub mod surface_quality;
// Midsurface: the mid-surface of a thin-walled solid (mitcad#2643).
pub mod midsurface;
// Solid offsets: a Combine cut's clearance grows its tools (mitcad#2928).
pub mod solid_offset;
// Check Geometry: what is wrong with a body's B-rep (mitcad#3113).
pub mod geometry_check;
// Separate pieces of a body: Split Body's Separate Pieces (mitcad#3208).
pub mod connected_pieces;
// Profile offsets of a solid Extrude or Revolve (mitcad#3211).
pub mod profile_offset;
// Copies of edges as free curves for Reference Geometry (mitcad#3360).
pub mod edge_copies;
// Free curves of given geometry: a sketch written to IGES (mitcad#3540).
pub mod free_curves;
// The order of a split face's pieces: patterns built once (mitcad#3751).
pub mod piece_order;
// Copies glued onto a body: patterns built once (mitcad#3815).
pub mod glued_join;
// Symmetry Check: faces by their mirror images in a plane (mitcad#3867).
pub mod symmetry_check;
// Vertex chamfers: corners of a solid cut off (mitcad#3943).
pub mod vertex_chamfer;
// Sketches on general cones and cylinders (mitcad#4290).
pub mod face_rulings;
// Replace face carrying its tangent chain (mitcad#4429).
pub mod replace_carried;
// Offset face carrying its tangent chain (mitcad#4531).
pub mod offset_carried;
// Knurls (mitcad#4614).
pub mod knurl;
// Faces narrower than a tolerance taken out of stored bodies (mitcad#4822).
pub mod sliver_faces;
// Wrap Body: bodies bent round an axis (mitcad#5024).
pub mod wrap_body;
// Face sets: the edges of a set of a body's faces (mitcad#5629).
pub mod face_set;
// Flat layers united in their plane: a board's copper (mitcad#5994).
pub mod flat_union;
// Surface types of faces: Surface Type Analysis (mitcad#5960).
pub mod surface_types;
// Flatten: faces laid flat as one net (mitcad#6260).
pub mod flatten;
// Solids given face by face: a board folded along a curved line (mitcad#6787).
pub mod exact_body;
// Rebuild Surface: faces with fewer control points (mitcad#6976).
pub mod rebuild_surface;
// The 3D annotations of STEP AP242 files (mitcad#7236).
pub mod step_annotations;
// Walls measured on a body's exact faces: Print Analysis (mitcad#8036).
pub mod wall_rays;
// The radius of a rounding read and set: Fillet Radius (mitcad#8202).
pub mod rounding_radius;

use std::sync::Arc;

use cxx::SharedPtr;
use mitcad_model::analysis::{
    CompareOptions, Comparison, EndCone, Interference, InterferenceCheck, Measurement,
    PhysicalProperties, Ring, Section, Selection, Separation, WithoutRings,
};
use mitcad_model::datum::{
    CurveGeometry, PathParameter, PathPoint, SurfaceGeometry, SurfacePoint, Vec3,
};
use mitcad_model::exchange::{
    ExportBody, ExportFormat, ExportOptions, FaceColor, LengthUnit, ReadOptions, StepSchema,
};
use mitcad_model::topo::FaceBoundaryRef;
use mitcad_model::{BodyKind, ImportBody};
use mitcad_model::{
    BooleanOp, BooleanOutput, BoundingBox, Chamfer, ChamferSize, EdgeInfo, EdgeName, ExtrudeSpec,
    FaceInfo, FaceName, FeatureUid, Kernel, KernelError, MassProperties, ProfileRegion,
    SketchFrame,
};
use mitcad_model::{Cylinder, ExtrudeFeatureSpec, HoleSpec, Plane, RevolveSpec, ThreadSpec};
use mitcad_model::{Instance, PrimitiveShape, PrimitiveSpec, TopoName, Transform};
// Face operations (F2).
use mitcad_model::{Datum, DatumPlane, VertexName};
use mitcad_model::{DraftSpec, FilletSet, FilletSize, ShellSpec, ToolInput};
// .f3d import (T1d).
use mitcad_model::EdgeMiddle;
use mitcad_model::FacePoints;
// Cancellation inside an operation (P7e).
use mitcad_model::RecomputeMonitor;
// Errors with their places (mitcad#1612).
use mitcad_model::notice::{FeatureError, PLACED_TAIL};

pub use shape::ffi::Shape;

fn failed(error: cxx::Exception) -> KernelError {
    failed_with(error.what())
}

/// The error of a C++ exception's message (`what`), as `failed` makes it.
/// A message the geometry kernel wrote with its places
/// (`mitcad/geometry/user_error.hpp`, mitcad#1612: the plain message, then
/// `\n[placed: {"message", "detail", "places"}]`) is split into them and
/// carried on in the model's form ([`FeatureError::text`]), so that the
/// model shows the message, paints the places and gives agents the detail;
/// a tail it cannot read stays text.
fn failed_with(what: &str) -> KernelError {
    match what {
        // A C++ allocation that failed outside the geometry's operations,
        // which say so themselves (mitcad#80): std::bad_alloc's message of
        // libstdc++ and libc++, and of MSVC's library.
        "std::bad_alloc" | "bad allocation" => KernelError::Failed(format!(
            "the geometry kernel: {}",
            KernelError::OUT_OF_MEMORY
        )),
        what if what.contains(PLACED_TAIL) => {
            KernelError::Failed(FeatureError::from_text(what).text())
        }
        what => KernelError::Failed(what.to_owned()),
    }
}

fn occt(shape: &SharedPtr<Shape>) -> Result<&Shape, KernelError> {
    shape
        .as_ref()
        .ok_or_else(|| KernelError::failed("the body has no shape"))
}

fn names(edges: &[EdgeName]) -> Vec<String> {
    edges.iter().map(ToString::to_string).collect()
}

fn shapes(list: &shape::ffi::ShapeList) -> Vec<SharedPtr<Shape>> {
    (0..list.size()).map(|i| list.at(i)).collect()
}

fn face_names(faces: &[FaceName]) -> Vec<String> {
    faces.iter().map(ToString::to_string).collect()
}

/// A [`ToolInput`] in the form of the face operation bridge.
struct Tool {
    spec: faceops::ffi::ToolSpec,
    shapes: cxx::UniquePtr<shape::ffi::ShapeList>,
    frame: profile::ffi::Frame,
    regions: Vec<profile::ffi::Region>,
}

impl Tool {
    fn new(input: &ToolInput<'_, SharedPtr<Shape>>) -> Result<Self, KernelError> {
        let mut tool = Tool {
            spec: faceops::ffi::ToolSpec {
                kind: faceops::ffi::ToolKind::Plane,
                origin: [0.0; 3],
                normal: [0.0, 0.0, 1.0],
                face: String::new(),
                curves: Vec::new(),
                extend: false,
            },
            shapes: shape::ffi::new_shape_list(),
            frame: profile::frame(&SketchFrame::XY),
            regions: Vec::new(),
        };
        match input {
            ToolInput::Plane { origin, normal } => {
                tool.spec.origin = *origin;
                tool.spec.normal = *normal;
            }
            ToolInput::Face { shape, face } => {
                occt(shape)?;
                tool.spec.kind = faceops::ffi::ToolKind::Face;
                tool.spec.face = face.to_string();
                tool.shapes.pin_mut().push((*shape).clone());
            }
            ToolInput::Body { shape } => {
                occt(shape)?;
                tool.spec.kind = faceops::ffi::ToolKind::Body;
                tool.shapes.pin_mut().push((*shape).clone());
            }
            ToolInput::Curves {
                frame,
                regions,
                curves,
                direction,
            } => {
                tool.spec.kind = faceops::ffi::ToolKind::Curves;
                tool.spec.normal = *direction;
                tool.spec.curves = curves.iter().map(|c| c.curve_name()).collect();
                tool.frame = profile::frame(frame);
                tool.regions = regions.iter().map(profile::region).collect();
            }
        }
        Ok(tool)
    }
}

pub struct OcctKernel;

unsafe extern "Rust" {
    /// Keeps the tables of the model's and the api's code compiled for
    /// [`OcctKernel`]. Defined in `core/ffi-parts`, which stands on the
    /// crates that compile it, above this one: a program without them does
    /// not link, where a call at its start could be forgotten.
    fn mitcad_ffi_keep_instances();
}

impl Kernel for OcctKernel {
    type Shape = SharedPtr<Shape>;
    // The crates of `core/ffi-parts` share out the code (W-156).
    type Instances = mitcad_model::instances::Elsewhere;

    fn keep_instances() {
        // SAFETY: `core/ffi-parts` defines it with this signature, in safe
        // code, and it may be called at any time.
        unsafe { mitcad_ffi_keep_instances() };
    }

    fn sheet_shape(
        &self,
        spec: &mitcad_model::sheet::SheetShapeSpec<'_>,
        _prefix: &str,
    ) -> Result<mitcad_model::sheet::SheetGeometry<Self::Shape>, KernelError> {
        sheet::shape(spec)
    }

    fn sheet_trim_domain(
        &self,
        spec: &mitcad_model::sheet::SheetTrimSpec<'_>,
    ) -> Result<mitcad_model::sheet::SheetTrimResult, KernelError> {
        sheet::trim(spec)
    }

    fn extrude(&self, spec: &ExtrudeSpec<'_>) -> Result<Self::Shape, KernelError> {
        let regions: Vec<profile::ffi::Region> = spec.regions.iter().map(profile::region).collect();
        let sweep = extrude::ffi::Sweep {
            direction: spec.direction,
            start: spec.start,
            end: spec.end,
        };
        extrude::ffi::extrude(
            &spec.feature.to_string(),
            &profile::frame(&spec.frame),
            &regions,
            &sweep,
        )
        .map_err(failed)
    }

    fn profile(
        &self,
        frame: &SketchFrame,
        regions: &[ProfileRegion],
    ) -> Result<Self::Shape, KernelError> {
        let regions: Vec<profile::ffi::Region> = regions.iter().map(profile::region).collect();
        profile::ffi::profile_shape(&profile::frame(frame), &regions).map_err(failed)
    }

    fn solids(&self, shape: &Self::Shape) -> Result<Vec<Self::Shape>, KernelError> {
        let list = query::ffi::solids(occt(shape)?).map_err(failed)?;
        Ok(shapes(&list))
    }

    fn boolean(
        &self,
        op: BooleanOp,
        targets: &[&Self::Shape],
        tool: &Self::Shape,
    ) -> Result<BooleanOutput<Self::Shape>, KernelError> {
        // Given up on a cancel, as the booleans below (mitcad#6181).
        boolean::output(targets, tool, move |targets, tool| match op {
            BooleanOp::Join => boolean::ffi::boolean_join(targets, tool),
            BooleanOp::Cut => boolean::ffi::boolean_cut(targets, tool),
            BooleanOp::Intersect => boolean::ffi::boolean_intersect(targets, tool),
        })
    }

    fn fillet(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        sets: &[FilletSet<'_>],
        rolling_ball_corners: bool,
    ) -> Result<Self::Shape, KernelError> {
        self.fillet_with_setbacks(feature, body, sets, rolling_ball_corners, &[])
    }

    fn chamfer(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        sets: &[Chamfer<'_>],
        corner: mitcad_model::features::ChamferCorner,
    ) -> Result<Self::Shape, KernelError> {
        self.chamfer_with_setbacks(feature, body, sets, corner, &[])
    }

    // Face operations (F2).

    fn shell(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        spec: &ShellSpec<'_>,
    ) -> Result<Self::Shape, KernelError> {
        let params = faceops::ffi::ShellParams {
            inside: spec.inside,
            outside: spec.outside,
            tangent_chain: spec.tangent_chain,
            rounded: spec.rounded,
            own_faces: spec.own.iter().map(|own| own.face.to_string()).collect(),
            own_inside: spec.own.iter().map(|own| own.inside).collect(),
            own_outside: spec.own.iter().map(|own| own.outside).collect(),
        };
        // OCCT's offsets look at their progress range only between their
        // steps: a call that does not return is given up (mitcad#1922).
        occt(body)?;
        let body = body.clone();
        let feature = feature.to_string();
        let faces = face_names(spec.faces);
        abandon::abandonable(move || {
            faceops::ffi::shell(&feature, occt(&body)?, &faces, &params).map_err(failed)
        })
    }

    fn draft(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        spec: &DraftSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        let plane = Tool::new(&spec.plane)?;
        let params = faceops::ffi::DraftParams {
            angle: spec.angle,
            two_sided: spec.angle2.is_some(),
            angle2: spec.angle2.unwrap_or(0.0),
            flip: spec.flip,
            tangent_chain: spec.tangent_chain,
            fixed_edges: spec.fixed_edges.iter().map(ToString::to_string).collect(),
            parting_edges: spec.parting_edges.iter().map(ToString::to_string).collect(),
            other_side: spec.other_side,
            has_pull: spec.pull.is_some(),
            pull: spec.pull.unwrap_or([0.0, 0.0, 1.0]),
            move_parting_line: spec.move_parting_line,
        };
        faceops::ffi::draft(
            &feature.to_string(),
            occt(body)?,
            &face_names(spec.faces),
            &plane.spec,
            &plane.shapes,
            &params,
        )
        .map_err(failed)
    }

    fn offset_faces(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        faces: &[FaceName],
        distance: f64,
        tangent_chain: bool,
    ) -> Result<Self::Shape, KernelError> {
        // As a shell's (mitcad#1922).
        occt(body)?;
        let body = body.clone();
        let feature = feature.to_string();
        let faces = face_names(faces);
        abandon::abandonable(move || {
            faceops::ffi::offset_faces(&feature, occt(&body)?, &faces, distance, tangent_chain)
                .map_err(failed)
        })
    }

    fn delete_faces(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        faces: &[FaceName],
    ) -> Result<Self::Shape, KernelError> {
        // Healing the body over the deleted faces is OCCT's defeaturing,
        // which looks at its progress range only between its steps; in a
        // fillet's retry it ran 300 s without returning (mitcad#1337): a
        // call that does not return is given up (mitcad#1922).
        occt(body)?;
        let body = body.clone();
        let feature = feature.to_string();
        let faces = face_names(faces);
        abandon::abandonable(move || {
            faceops::ffi::delete_faces(&feature, occt(&body)?, &faces).map_err(failed)
        })
    }

    fn replace_faces(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        faces: &[FaceName],
        target: &ToolInput<'_, Self::Shape>,
        tangent_chain: bool,
    ) -> Result<Self::Shape, KernelError> {
        let target = Tool::new(target)?;
        faceops::ffi::replace_faces(
            &feature.to_string(),
            occt(body)?,
            &face_names(faces),
            &target.spec,
            &target.shapes,
            tangent_chain,
        )
        .map_err(failed)
    }

    fn split_body(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        tool: &ToolInput<'_, Self::Shape>,
        extend: bool,
    ) -> Result<Vec<Self::Shape>, KernelError> {
        let mut tool = Tool::new(tool)?;
        tool.spec.extend = extend;
        let pieces = faceops::ffi::split_body(
            &feature.to_string(),
            occt(body)?,
            &tool.spec,
            &tool.shapes,
            &tool.frame,
            &tool.regions,
        )
        .map_err(failed)?;
        Ok(shapes(&pieces))
    }

    fn split_sheet(
        &self,
        body: &Self::Shape,
        tool: &ToolInput<'_, Self::Shape>,
        extend: bool,
    ) -> Result<Vec<Self::Shape>, KernelError> {
        let mut tool = Tool::new(tool)?;
        tool.spec.extend = extend;
        let pieces = faceops::ffi::split_sheet(
            occt(body)?,
            &tool.spec,
            &tool.shapes,
            &tool.frame,
            &tool.regions,
        )
        .map_err(failed)?;
        Ok(shapes(&pieces))
    }

    fn split_faces(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        faces: &[FaceName],
        tool: &ToolInput<'_, Self::Shape>,
        extend: bool,
    ) -> Result<Self::Shape, KernelError> {
        let mut tool = Tool::new(tool)?;
        tool.spec.extend = extend;
        faceops::ffi::split_faces(
            &feature.to_string(),
            occt(body)?,
            &face_names(faces),
            &tool.spec,
            &tool.shapes,
            &tool.frame,
            &tool.regions,
        )
        .map_err(failed)
    }

    fn count_edges(&self, shape: &Self::Shape, edge: &EdgeName) -> usize {
        shape
            .as_ref()
            .map_or(0, |s| query::ffi::count_edges(s, &edge.to_string()))
    }

    fn count_faces(&self, shape: &Self::Shape, face: &FaceName) -> Result<usize, KernelError> {
        Ok(query::ffi::count_faces(occt(shape)?, &face.to_string()))
    }

    fn faces(&self, shape: &Self::Shape) -> Result<Vec<FaceInfo>, KernelError> {
        let faces = query::ffi::faces(occt(shape)?).map_err(failed)?;
        Ok(faces
            .into_iter()
            .map(|f| FaceInfo {
                names: f.names,
                surface: f.surface,
                area: f.area,
            })
            .collect())
    }

    fn edges(&self, shape: &Self::Shape) -> Result<Vec<EdgeInfo>, KernelError> {
        let edges = query::ffi::edges(occt(shape)?).map_err(failed)?;
        Ok(edges
            .into_iter()
            .map(|e| EdgeInfo {
                name: (!e.name.is_empty()).then_some(e.name),
                curve: e.curve,
                length: e.length,
            })
            .collect())
    }

    fn mass_properties(&self, shape: &Self::Shape) -> Result<MassProperties, KernelError> {
        let props = query::ffi::mass_properties(occt(shape)?).map_err(failed)?;
        Ok(MassProperties {
            volume: props.volume,
            area: props.area,
            center: props.center,
        })
    }

    fn bounding_box(&self, shape: &Self::Shape) -> Result<Option<BoundingBox>, KernelError> {
        let bounds = query::ffi::bounding_box(occt(shape)?).map_err(failed)?;
        Ok((!bounds.empty).then_some(BoundingBox {
            min: bounds.min,
            max: bounds.max,
        }))
    }

    fn enclosing_box(&self, shape: &Self::Shape) -> Result<Option<BoundingBox>, KernelError> {
        let bounds = query::ffi::enclosing_box(occt(shape)?).map_err(failed)?;
        Ok((!bounds.empty).then_some(BoundingBox {
            min: bounds.min,
            max: bounds.max,
        }))
    }

    // Imported bodies and data exchange (exchange.rs).

    fn import_brep(
        &self,
        feature: FeatureUid,
        data: &[u8],
        first_face: u32,
    ) -> Result<(Self::Shape, u32), KernelError> {
        let shape =
            exchange::ffi::import_brep(&feature.to_string(), data, first_face).map_err(failed)?;
        let faces = u32::try_from(exchange::ffi::face_count(occt(&shape)?))
            .map_err(|_| KernelError::failed("the body has too many faces"))?;
        Ok((shape, faces))
    }

    fn brep_data(&self, shape: &Self::Shape) -> Result<Vec<u8>, KernelError> {
        exchange::ffi::brep_data(occt(shape)?).map_err(failed)
    }

    fn compound(&self, shapes: &[Self::Shape]) -> Result<Self::Shape, KernelError> {
        let mut list = shape::ffi::new_shape_list();
        for shape in shapes {
            occt(shape)?;
            list.pin_mut().push(shape.clone());
        }
        exchange::ffi::compound(&list).map_err(failed)
    }

    fn body_kind(&self, shape: &Self::Shape) -> Result<BodyKind, KernelError> {
        Ok(match exchange::ffi::body_kind(occt(shape)?) {
            exchange::ffi::BodyKind::Solid => BodyKind::Solid,
            exchange::ffi::BodyKind::Sheet => BodyKind::Sheet,
            exchange::ffi::BodyKind::Mesh => BodyKind::Mesh,
            _ => BodyKind::Empty,
        })
    }

    fn read_file(
        &self,
        path: &str,
        options: &ReadOptions,
    ) -> Result<Vec<ImportBody<Self::Shape>>, KernelError> {
        let mut list = shape::ffi::new_shape_list();
        let infos =
            exchange::ffi::read_file(path, options.unit_mm, list.pin_mut()).map_err(failed)?;
        Ok(infos
            .into_iter()
            .zip(shapes(&list))
            .map(|(info, shape)| ImportBody {
                name: (!info.name.is_empty()).then_some(info.name),
                color: info.has_color.then_some(info.color),
                shape,
                face_colors: info
                    .face_colors
                    .iter()
                    .map(|f| FaceColor {
                        face: f.face,
                        color: f.color,
                    })
                    .collect(),
            })
            .collect())
    }

    fn write_file(
        &self,
        path: &str,
        bodies: &[ExportBody<'_, Self::Shape>],
        options: &ExportOptions,
    ) -> Result<(), KernelError> {
        use exchange::ffi::{
            BodyInfo, BodyPlacement, ExportFormat as Format, ExportSettings, LengthUnit as Unit,
        };
        let mut list = shape::ffi::new_shape_list();
        let mut infos = Vec::with_capacity(bodies.len());
        for body in bodies {
            occt(body.shape)?;
            list.pin_mut().push(body.shape.clone());
            infos.push(BodyInfo {
                name: body.name.to_owned(),
                has_color: body.color.is_some(),
                color: body.color.unwrap_or_default(),
                placements: body
                    .placements
                    .iter()
                    .map(|p| BodyPlacement {
                        rotation: std::array::from_fn(|i| p.transform.linear[i / 3][i % 3]),
                        translation: p.transform.translation,
                        name: p.name.clone(),
                    })
                    .collect(),
                face_colors: body
                    .face_colors
                    .iter()
                    .map(|f| exchange::ffi::FaceColor {
                        face: f.face,
                        color: f.color,
                    })
                    .collect(),
            });
        }
        let tolerance = options.refinement.tolerance();
        let settings = ExportSettings {
            format: match options.format {
                ExportFormat::Step => Format::Step,
                ExportFormat::Iges => Format::Iges,
                ExportFormat::Stl => Format::Stl,
                ExportFormat::Obj => Format::Obj,
                ExportFormat::Brep => Format::Brep,
                // The model writes 3MF from triangle_mesh.
                ExportFormat::ThreeMf => return Err(KernelError::Unsupported("3MF files")),
                // And USDZ from face_meshes (mitcad#123).
                ExportFormat::Usdz => return Err(KernelError::Unsupported("USDZ files")),
                // And URDF packages from triangle_mesh (mitcad#2100).
                ExportFormat::Urdf => return Err(KernelError::Unsupported("URDF files")),
            },
            ap242: options.step_schema == StepSchema::Ap242,
            unit: match options.unit {
                LengthUnit::Millimeter => Unit::Millimeter,
                LengthUnit::Centimeter => Unit::Centimeter,
                LengthUnit::Meter => Unit::Meter,
                LengthUnit::Inch => Unit::Inch,
                LengthUnit::Foot => Unit::Foot,
            },
            deviation: tolerance.deviation,
            angle: tolerance.angle,
            face_triangles: tolerance.face_triangles,
            ascii: options.ascii,
        };
        exchange::ffi::write_file(path, &list, &infos, &settings).map_err(failed)
    }

    // Transforms, patterns, mirrors, combine and primitives (F4).

    fn transform_shape(
        &self,
        shape: &Self::Shape,
        map: &Transform,
        instance: Option<Instance>,
    ) -> Result<Self::Shape, KernelError> {
        let affine = transform::ffi::Affine {
            linear: std::array::from_fn(|i| map.linear[i / 3][i % 3]),
            translation: map.translation,
        };
        let rename = instance.map(|i| i.prefix()).unwrap_or_default();
        transform::ffi::transform_shape(occt(shape)?, &affine, &rename).map_err(failed)
    }

    fn move_shape(
        &self,
        shape: &Self::Shape,
        map: &Transform,
        instance: Option<Instance>,
    ) -> Result<Self::Shape, KernelError> {
        let affine = transform::ffi::Affine {
            linear: std::array::from_fn(|i| map.linear[i / 3][i % 3]),
            translation: map.translation,
        };
        let rename = instance.map(|i| i.prefix()).unwrap_or_default();
        transform::ffi::move_shape(occt(shape)?, &affine, &rename).map_err(failed)
    }

    fn unite(&self, shapes: &[&Self::Shape]) -> Result<Self::Shape, KernelError> {
        boolean::of_list(shapes, |list| transform::ffi::unite(list).map_err(failed))
    }

    fn face_tool(
        &self,
        body: &Self::Shape,
        faces: &[FaceName],
    ) -> Result<(Self::Shape, BooleanOp), KernelError> {
        let faces: Vec<String> = faces.iter().map(ToString::to_string).collect();
        let tool = transform::ffi::face_tool(occt(body)?, &faces).map_err(failed)?;
        let op = if tool.material() {
            BooleanOp::Join
        } else {
            BooleanOp::Cut
        };
        Ok((tool.tool(), op))
    }

    fn primitive(&self, spec: &PrimitiveSpec) -> Result<Self::Shape, KernelError> {
        use transform::ffi::{PrimitiveInput, PrimitiveKind};
        let input = match spec.shape {
            PrimitiveShape::Box {
                length,
                width,
                height,
            } => PrimitiveInput {
                kind: PrimitiveKind::Box,
                sizes: [length, width, height],
            },
            PrimitiveShape::Cylinder { radius, height } => PrimitiveInput {
                kind: PrimitiveKind::Cylinder,
                sizes: [radius, 0.0, height],
            },
            PrimitiveShape::Sphere { radius } => PrimitiveInput {
                kind: PrimitiveKind::Sphere,
                sizes: [radius, 0.0, 0.0],
            },
            PrimitiveShape::Torus {
                major_radius,
                minor_radius,
            } => PrimitiveInput {
                kind: PrimitiveKind::Torus,
                sizes: [major_radius, minor_radius, 0.0],
            },
            PrimitiveShape::Cone {
                radius,
                top_radius,
                height,
            } => PrimitiveInput {
                kind: PrimitiveKind::Cone,
                sizes: [radius, top_radius, height],
            },
            PrimitiveShape::Tube {
                outer_radius,
                inner_radius,
                height,
            } => PrimitiveInput {
                kind: PrimitiveKind::Tube,
                sizes: [outer_radius, inner_radius, height],
            },
        };
        transform::ffi::primitive(
            &spec.feature.to_string(),
            &profile::frame(&spec.frame),
            &input,
        )
        .map_err(failed)
    }

    // Construction geometry (F5).

    fn face_geometry(
        &self,
        shape: &Self::Shape,
        face: &FaceName,
    ) -> Result<SurfaceGeometry, KernelError> {
        datum::ffi::datum_face_geometry(occt(shape)?, &face.to_string())
            .map(datum::surface)
            .map_err(failed)
    }

    fn edge_geometry(
        &self,
        shape: &Self::Shape,
        edge: &EdgeName,
    ) -> Result<CurveGeometry, KernelError> {
        datum::ffi::datum_edge_geometry(occt(shape)?, &edge.to_string())
            .map(datum::curve)
            .map_err(failed)
    }

    fn vertex_point(&self, shape: &Self::Shape, vertex: &VertexName) -> Result<Vec3, KernelError> {
        datum::ffi::datum_vertex_point(occt(shape)?, &vertex.to_string())
            .map(|p| p.xyz)
            .map_err(failed)
    }

    fn vertex_before_merge(
        &self,
        shape: &Self::Shape,
        vertex: &VertexName,
        joined: &[mitcad_model::topo::FaceName],
    ) -> Result<Option<VertexName>, KernelError> {
        let joined: Vec<String> = joined.iter().map(ToString::to_string).collect();
        let name =
            datum::ffi::datum_vertex_before_merge(occt(shape)?, &vertex.to_string(), &joined)
                .map_err(failed)?;
        Ok(name.parse::<VertexName>().ok())
    }

    fn edge_before_merge(
        &self,
        shape: &Self::Shape,
        edge: &EdgeName,
    ) -> Result<Option<mitcad_model::kernel::BeforeMerge<EdgeName>>, KernelError> {
        datum::ffi::datum_edge_before_merge(occt(shape)?, &edge.to_string())
            .map(datum::before_merge)
            .map_err(failed)
    }

    fn face_before_merge(
        &self,
        shape: &Self::Shape,
        face: &mitcad_model::topo::FaceName,
    ) -> Result<Option<mitcad_model::kernel::BeforeMerge<mitcad_model::topo::FaceName>>, KernelError>
    {
        datum::ffi::datum_face_before_merge(occt(shape)?, &face.to_string())
            .map(datum::before_merge)
            .map_err(failed)
    }

    fn edge_vertices(
        &self,
        shape: &Self::Shape,
        edge: &EdgeName,
    ) -> Result<[(usize, [f64; 3]); 2], KernelError> {
        let vertices =
            datum::ffi::datum_edge_vertices(occt(shape)?, &edge.to_string()).map_err(failed)?;
        Ok([
            (vertices.first.index, vertices.first.point),
            (vertices.last.index, vertices.last.point),
        ])
    }

    fn path_point(
        &self,
        shape: &Self::Shape,
        edges: &[EdgeName],
        at: PathParameter,
    ) -> Result<PathPoint, KernelError> {
        let (mode, value, near) = datum::path_parameter(at);
        let point = datum::ffi::datum_path_point(
            occt(shape)?,
            &names(edges),
            mode,
            value,
            &datum::vec(near),
        )
        .map_err(failed)?;
        Ok(PathPoint {
            point: point.point,
            tangent: point.direction,
        })
    }

    fn face_point_normal(
        &self,
        shape: &Self::Shape,
        face: &FaceName,
        near: Vec3,
    ) -> Result<SurfacePoint, KernelError> {
        let point =
            datum::ffi::datum_face_point(occt(shape)?, &face.to_string(), &datum::vec(near))
                .map_err(failed)?;
        Ok(SurfacePoint {
            point: point.point,
            normal: point.direction,
        })
    }

    fn datum_shape(&self, datum: &Datum, size: f64) -> Result<Self::Shape, KernelError> {
        match datum {
            Datum::Plane(plane) => datum::ffi::datum_plane_shape(
                &datum::vec(plane.origin),
                &datum::vec(plane.normal()),
                &datum::vec(plane.x_axis),
                size,
            ),
            Datum::Axis(axis) => datum::ffi::datum_axis_shape(
                &datum::vec(axis.origin),
                &datum::vec(axis.direction),
                size,
            ),
            Datum::Point(point) => datum::ffi::datum_point_shape(&datum::vec(point.point)),
        }
        .map_err(failed)
    }

    // Analysis (F5).

    fn physical_properties(
        &self,
        shape: &Self::Shape,
        density: f64,
    ) -> Result<PhysicalProperties, KernelError> {
        analysis::ffi::analysis_properties(occt(shape)?, density)
            .map(analysis::properties)
            .map_err(failed)
    }

    fn measure(&self, selection: &Selection<'_, Self::Shape>) -> Result<Measurement, KernelError> {
        analysis::ffi::analysis_measure(occt(selection.shape)?, &sub_name(selection))
            .map(analysis::measurement)
            .map_err(failed)
    }

    fn measure_between(
        &self,
        a: &Selection<'_, Self::Shape>,
        b: &Selection<'_, Self::Shape>,
    ) -> Result<Separation, KernelError> {
        analysis::ffi::analysis_between(occt(a.shape)?, &sub_name(a), occt(b.shape)?, &sub_name(b))
            .map(analysis::separation)
            .map_err(failed)
    }

    fn nearest_point(
        &self,
        selection: &Selection<'_, Self::Shape>,
        to: [f64; 3],
    ) -> Result<[f64; 3], KernelError> {
        let [x, y, z] = to;
        analysis::ffi::analysis_nearest(occt(selection.shape)?, &sub_name(selection), x, y, z)
            .map(|nearest| nearest.point)
            .map_err(failed)
    }

    fn maximum_face_gap(
        &self,
        a: &Selection<'_, Self::Shape>,
        b: &Selection<'_, Self::Shape>,
    ) -> Result<Option<f64>, KernelError> {
        analysis::ffi::analysis_face_gap(occt(a.shape)?, &sub_name(a), occt(b.shape)?, &sub_name(b))
            .map(analysis::maximum_face_gap)
            .map_err(failed)
    }

    fn interference_check(
        &self,
        bodies: &[&Self::Shape],
        min_volume: f64,
    ) -> Result<InterferenceCheck<Self::Shape>, KernelError> {
        let found = analysis::ffi::analysis_interferences(&*shape_list(bodies)?, min_volume)
            .map_err(failed)?;
        Ok(InterferenceCheck {
            pairs: (0..found.count())
                .map(|i| Interference {
                    first: found.first(i),
                    second: found.second(i),
                    volume: found.volume(i),
                    shape: found.shape(i),
                })
                .collect(),
            uncomputed: (0..found.uncomputed_count())
                .map(|i| (found.uncomputed_first(i), found.uncomputed_second(i)))
                .collect(),
        })
    }

    fn without_rings(
        &self,
        overlap: &Self::Shape,
        rings: &[Ring],
    ) -> Result<WithoutRings<Self::Shape>, KernelError> {
        let rings: Vec<analysis::ffi::AnalysisRing> = rings
            .iter()
            .map(|ring| analysis::ffi::AnalysisRing {
                origin: ring.origin,
                axis: ring.axis,
                length: ring.length,
                inner: ring.inner,
                outer: ring.outer,
            })
            .collect();
        let left = analysis::ffi::analysis_without_rings(occt(overlap)?, &rings).map_err(failed)?;
        Ok(WithoutRings {
            excused: left.excused,
            remaining: left.remaining,
            shape: left.shape,
        })
    }

    fn end_cones(
        &self,
        shape: &Self::Shape,
        cylinder: &Cylinder,
    ) -> Result<Vec<EndCone>, KernelError> {
        let found = analysis::ffi::analysis_end_cones(
            occt(shape)?,
            &cylinder.axis.origin,
            &cylinder.axis.direction,
            cylinder.radius,
            cylinder.internal,
        )
        .map_err(failed)?;
        Ok(found
            .into_iter()
            .map(|cone| EndCone {
                junction: cone.junction,
                near: cone.near_end,
                far: cone.far_end,
                slope: cone.slope,
            })
            .collect())
    }

    fn faces_along(
        &self,
        shape: &Self::Shape,
        faces: &[FaceName],
        axis: &mitcad_model::kernel::Axis,
    ) -> Result<Option<[f64; 2]>, KernelError> {
        let names: Vec<String> = faces.iter().map(ToString::to_string).collect();
        let span = analysis::ffi::analysis_faces_along(
            occt(shape)?,
            &names,
            &axis.origin,
            &axis.direction,
        )
        .map_err(failed)?;
        Ok(span.found.then_some([span.low, span.high]))
    }

    fn section(
        &self,
        shape: &Self::Shape,
        plane: &DatumPlane,
    ) -> Result<Section<Self::Shape>, KernelError> {
        let section = analysis::ffi::analysis_section(occt(shape)?, &analysis_plane(plane))
            .map_err(failed)?;
        Ok(section_of(&section))
    }

    fn clip(&self, shape: &Self::Shape, plane: &DatumPlane) -> Result<Self::Shape, KernelError> {
        let clipped =
            analysis::ffi::analysis_clip(occt(shape)?, &analysis_plane(plane)).map_err(failed)?;
        // Null: the plane leaves the body whole, which is then the body's
        // own shape (the view keeps it drawn as it is, mitcad#438).
        Ok(if clipped.is_null() {
            shape.clone()
        } else {
            clipped
        })
    }

    fn section_all(
        &self,
        items: &[(&Self::Shape, DatumPlane)],
    ) -> Vec<Result<Section<Self::Shape>, KernelError>> {
        let shapes: Vec<&Self::Shape> = items.iter().map(|(shape, _)| *shape).collect();
        let Ok(list) = shape_list(&shapes) else {
            return items
                .iter()
                .map(|(shape, plane)| self.section(shape, plane))
                .collect();
        };
        let planes: Vec<_> = items
            .iter()
            .map(|(_, plane)| analysis_plane(plane))
            .collect();
        match analysis::ffi::analysis_section_all(&list, &planes) {
            Ok(sections) => (0..items.len())
                .map(|i| {
                    let section = sections.section(i);
                    match section.as_ref() {
                        Some(section) => Ok(section_of(section)),
                        None => Err(failed_with(&sections.error(i))),
                    }
                })
                .collect(),
            Err(error) => {
                let error = failed(error);
                items.iter().map(|_| Err(error.clone())).collect()
            }
        }
    }

    fn clip_all(
        &self,
        items: &[(&Self::Shape, DatumPlane)],
    ) -> Vec<Result<Self::Shape, KernelError>> {
        clip_all_on_cores(self, items)
    }

    fn detach_all(
        &self,
        items: &[(&Self::Shape, DatumPlane)],
    ) -> Vec<Result<Option<Self::Shape>, KernelError>> {
        let shapes: Vec<&Self::Shape> = items.iter().map(|(shape, _)| *shape).collect();
        let list = match shape_list(&shapes) {
            Ok(list) => list,
            Err(error) => return items.iter().map(|_| Err(error.clone())).collect(),
        };
        let planes: Vec<_> = items
            .iter()
            .map(|(_, plane)| analysis_plane(plane))
            .collect();
        match analysis::ffi::analysis_detach_all(&list, &planes) {
            Ok(detached) => (0..items.len())
                .map(|i| {
                    let error = detached.error(i);
                    if !error.is_empty() {
                        return Err(failed_with(&error));
                    }
                    let copy = detached.shape(i);
                    // Null: the plane passes the shape.
                    Ok(if copy.is_null() { None } else { Some(copy) })
                })
                .collect(),
            Err(error) => {
                let error = failed(error);
                items.iter().map(|_| Err(error.clone())).collect()
            }
        }
    }

    fn independent_copies(&self, shapes: &[&Self::Shape]) -> Result<Vec<Self::Shape>, KernelError> {
        let copies =
            analysis::ffi::analysis_independent_copies(&*shape_list(shapes)?).map_err(failed)?;
        Ok((0..copies.size()).map(|i| copies.at(i)).collect())
    }

    fn compare_step(
        &self,
        shapes: &[&Self::Shape],
        path: &str,
        options: &CompareOptions,
    ) -> Result<Comparison, KernelError> {
        analysis::ffi::analysis_compare_step(
            &*shape_list(shapes)?,
            path,
            options.step_body.as_deref().unwrap_or(""),
            options.samples,
            options.fuzzy,
            options.seconds.unwrap_or(0.0),
            options.booleans_above,
        )
        .map(analysis::comparison)
        .map_err(failed)
    }

    // Profile features (F1).

    fn extrude_feature(
        &self,
        spec: &ExtrudeFeatureSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        let regions: Vec<profile::ffi::Region> = spec.regions.iter().map(profile::region).collect();
        let mut bodies = profile_feature::Bodies::default();
        let input = profile_feature::extrude_input(spec, &mut bodies)?;
        let feature = spec.feature.to_string();
        let frame = profile::frame(&spec.frame);
        let call = move || {
            profile_feature::ffi::extrude_feature(
                &feature,
                &frame,
                &regions,
                &input,
                &bodies.list(),
            )
            .map_err(failed)
        };
        // A tapered side's walls are leaned by steps of OCCT that do not
        // look at their progress range (the profile offset in its plane
        // where the leaned walls meet or vanish, the draft, the sewing of
        // the leaned walls): such a call that did not return held a Cut's
        // preview, and with it the panel's Cancel, for good (GitHub
        // mitcad/Mitcad#1625, mitcad#4673). It is given up on a cancel only,
        // never at the kernel's time limit: tapered outlines of hundreds of
        // segments take minutes where their walls meet (mitcad#2881), longer
        // than the limit, and must still compute (abandonable_on_cancel); an
        // extrusion without a taper runs here, as before.
        if spec.side1.leans() || spec.side2.as_ref().is_some_and(|side| side.leans()) {
            abandon::abandonable_on_cancel(call)
        } else {
            call()
        }
    }

    fn revolve(&self, spec: &RevolveSpec<'_, Self::Shape>) -> Result<Self::Shape, KernelError> {
        let regions: Vec<profile::ffi::Region> = spec.regions.iter().map(profile::region).collect();
        let mut bodies = profile_feature::Bodies::default();
        let input = profile_feature::revolve_input(spec, &mut bodies)?;
        profile_feature::ffi::revolve(
            &spec.feature.to_string(),
            &profile::frame(&spec.frame),
            &regions,
            &input,
            &bodies.list(),
        )
        .map_err(failed)
    }

    fn hole_tool(&self, spec: &HoleSpec<'_, Self::Shape>) -> Result<Self::Shape, KernelError> {
        let mut bodies = profile_feature::Bodies::default();
        let input = profile_feature::hole_input(spec, &mut bodies)?;
        let feature = spec.feature.to_string();
        // Its revolution, the measuring of the bodies it goes through and
        // the booleans of a pocket or a bridged recess do not all look for a
        // cancel: given up on one (mitcad#8156), never at the time limit, as
        // a boolean of large bodies (To Next) may take longer.
        abandon::abandonable_on_cancel(move || {
            profile_feature::ffi::hole_tool(&feature, &input, &bodies.list()).map_err(failed)
        })
    }

    fn modeled_thread(
        &self,
        body: &Self::Shape,
        spec: &ThreadSpec<'_>,
    ) -> Result<Self::Shape, KernelError> {
        // A modelled thread's grooves are OCCT's pipe shell along the
        // helix, which does not look at its progress range: a cancel during
        // the sweep waited for the whole call (seconds on a loaded host,
        // mitcad#2887), so the call is given up as the sweeps' are
        // (mitcad#1922).
        occt(body)?;
        let body = body.clone();
        let feature = spec.feature.to_string();
        let input = profile_feature::thread_input(spec);
        abandon::abandonable(move || {
            profile_feature::ffi::modeled_thread(&feature, occt(&body)?, &input).map_err(failed)
        })
    }

    fn threaded_shell(
        &self,
        shell: FeatureUid,
        threaded: &Self::Shape,
        plain: &Self::Shape,
        hollow_plain: &Self::Shape,
        spec: &ThreadSpec<'_>,
        wall: f64,
    ) -> Result<Self::Shape, KernelError> {
        // (Given up on a cancel as the thread itself is, mitcad#2887.)
        occt(threaded)?;
        occt(plain)?;
        occt(hollow_plain)?;
        let (threaded, plain, hollow_plain) =
            (threaded.clone(), plain.clone(), hollow_plain.clone());
        let shell = shell.to_string();
        let thread = spec.feature.to_string();
        let input = profile_feature::thread_input(spec);
        abandon::abandonable(move || {
            profile_feature::ffi::threaded_shell(
                &shell,
                &thread,
                occt(&threaded)?,
                occt(&plain)?,
                occt(&hollow_plain)?,
                &input,
                wall,
            )
            .map_err(failed)
        })
    }

    fn face_plane(&self, shape: &Self::Shape, face: &FaceName) -> Result<Plane, KernelError> {
        profile_feature::ffi::face_plane(occt(shape)?, &face.to_string())
            .map(profile_feature::plane)
            .map_err(failed)
    }

    fn face_cylinder(&self, shape: &Self::Shape, face: &FaceName) -> Result<Cylinder, KernelError> {
        profile_feature::ffi::face_cylinder(occt(shape)?, &face.to_string())
            .map(profile_feature::cylinder)
            .map_err(failed)
    }

    // Projected geometry (S1).

    fn curves_of(
        &self,
        shape: &Self::Shape,
        name: &TopoName,
    ) -> Result<Vec<mitcad_model::Curve3>, KernelError> {
        let curves =
            sketch_ref::ffi::model_curves(occt(shape)?, &name.to_string()).map_err(failed)?;
        Ok(curves.iter().map(sketch_ref::curve).collect())
    }

    fn face_boundary(
        &self,
        shape: &Self::Shape,
        face: &FaceName,
    ) -> Result<Vec<(FaceBoundaryRef, mitcad_model::Curve3)>, KernelError> {
        let curves =
            sketch_ref::ffi::face_boundary(occt(shape)?, &face.to_string()).map_err(failed)?;
        curves
            .iter()
            .map(|c| {
                let name = c.name.parse::<FaceBoundaryRef>().map_err(|error| {
                    KernelError::failed(format!("invalid face boundary edge name: {error}"))
                })?;
                Ok((name, sketch_ref::curve(&c.curve)))
            })
            .collect()
    }

    // FreeCAD import (.FCStd).

    fn indexed_element(
        &self,
        shape: &Self::Shape,
        kind: mitcad_model::ElementKind,
        index: usize,
    ) -> Result<Option<mitcad_model::IndexedElement>, KernelError> {
        let kind = match kind {
            mitcad_model::ElementKind::Face => b'F',
            mitcad_model::ElementKind::Edge => b'E',
            mitcad_model::ElementKind::Vertex => b'V',
        };
        let element =
            sketch_ref::ffi::indexed_element(occt(shape)?, kind, index).map_err(failed)?;
        Ok(element.found.then(|| mitcad_model::IndexedElement {
            name: (!element.name.is_empty()).then(|| element.name.clone()),
            curves: element.curves.iter().map(sketch_ref::curve).collect(),
        }))
    }

    // .f3d import (T1).

    fn boundary_distances(
        &self,
        shape: &Self::Shape,
        points: &[Vec3],
    ) -> Result<Vec<f64>, KernelError> {
        let flat: Vec<f64> = points.iter().flatten().copied().collect();
        analysis::ffi::analysis_boundary_distances(occt(shape)?, &flat).map_err(failed)
    }

    fn points_inside(
        &self,
        shape: &Self::Shape,
        points: &[Vec3],
    ) -> Result<Vec<bool>, KernelError> {
        let flat: Vec<f64> = points.iter().flatten().copied().collect();
        analysis::ffi::analysis_points_inside(occt(shape)?, &flat).map_err(failed)
    }

    fn face_count(&self, shape: &Self::Shape) -> Result<usize, KernelError> {
        analysis::ffi::analysis_face_count(occt(shape)?).map_err(failed)
    }

    fn edge_count(&self, shape: &Self::Shape) -> Result<usize, KernelError> {
        analysis::ffi::analysis_edge_count(occt(shape)?).map_err(failed)
    }

    fn edge_middles(&self, shape: &Self::Shape) -> Result<Vec<EdgeMiddle>, KernelError> {
        let middles = analysis::ffi::analysis_edge_middles(occt(shape)?).map_err(failed)?;
        Ok(middles
            .into_iter()
            .map(|m| EdgeMiddle {
                name: m.name,
                point: m.point,
                tangent: m.tangent,
                length: m.length,
            })
            .collect())
    }

    fn face_points(&self, shape: &Self::Shape) -> Result<Vec<FacePoints>, KernelError> {
        let faces = analysis::ffi::analysis_face_points(occt(shape)?).map_err(failed)?;
        Ok(faces
            .into_iter()
            .map(|f| FacePoints {
                name: f.name,
                points: f.points.as_chunks::<3>().0.to_vec(),
            })
            .collect())
    }

    fn compare_shapes(
        &self,
        a: &[&Self::Shape],
        b: &[&Self::Shape],
        options: &CompareOptions,
    ) -> Result<Comparison, KernelError> {
        let owned = |shapes: &[&Self::Shape]| -> Vec<Self::Shape> {
            shapes.iter().map(|s| (*s).clone()).collect()
        };
        let (a, b, options) = (owned(a), owned(b), options.clone());
        // (Its time limit is looked at between its steps only, and one step
        // may not return: on a thread of its own under a monitor, given up
        // when that is cancelled, mitcad#6827.)
        abandon::abandonable_on_cancel(move || {
            let list = |shapes: &[Self::Shape]| shape_list(&shapes.iter().collect::<Vec<_>>());
            analysis::ffi::analysis_compare_shapes(
                &*list(&a)?,
                &*list(&b)?,
                options.samples,
                options.fuzzy,
                options.seconds.unwrap_or(0.0),
                options.booleans_above,
                options.b_sliver_width,
                options.resolution,
                options.volumes,
            )
            .map(analysis::comparison)
            .map_err(failed)
        })
    }

    // Sweeps, lofts, pipes, coils, ribs and webs (F3; sweeps.rs).

    fn sweep(&self, spec: &mitcad_model::SweepSpec<'_>) -> Result<Self::Shape, KernelError> {
        sweeps::sweep(spec)
    }

    fn loft(
        &self,
        spec: &mitcad_model::LoftSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        sweeps::loft(spec)
    }

    fn pipe(&self, spec: &mitcad_model::PipeSpec<'_>) -> Result<Self::Shape, KernelError> {
        sweeps::pipe(spec)
    }

    fn coil(&self, spec: &mitcad_model::CoilSpec) -> Result<Self::Shape, KernelError> {
        sweeps::coil(spec)
    }

    fn rib(
        &self,
        spec: &mitcad_model::RibSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        sweeps::rib(spec)
    }

    // Sketch text (P3).

    fn font_glyphs(
        &self,
        request: &mitcad_model::FontRequest<'_>,
    ) -> Result<mitcad_model::FontGlyphs, KernelError> {
        text::font_glyphs(request)
    }

    // Model warnings (P9).

    fn notes(&self, shape: &Self::Shape) -> Vec<String> {
        occt(shape).map_or_else(|_| Vec::new(), dressup::ffi::shape_notes)
    }

    // The result store (P7d).

    fn shape_bytes(&self, shape: &Self::Shape) -> Result<Vec<u8>, KernelError> {
        let bytes = persist::ffi::shape_bytes(occt(shape)?).map_err(failed)?;
        Ok(bytes.as_bytes().to_vec())
    }

    fn shape_from_bytes(&self, bytes: &[u8]) -> Result<Self::Shape, KernelError> {
        persist::ffi::shape_from_bytes(bytes).map_err(failed)
    }

    fn shape_memory(&self, shape: &Self::Shape) -> u64 {
        occt(shape).map_or(0, persist::ffi::shape_memory)
    }

    // Cancellation inside an operation (P7e).

    fn interruptible<R>(&self, monitor: &Arc<RecomputeMonitor>, f: impl FnOnce() -> R) -> R {
        cancel::interruptible(monitor, f)
    }

    // Triangle meshes for 3D printing (3MF export, mitcad#13).

    fn triangle_mesh(
        &self,
        shape: &Self::Shape,
        tolerance: &mitcad_model::exchange::MeshTolerance,
    ) -> Result<mitcad_model::exchange::TriangleMesh, KernelError> {
        mesh::triangle_mesh(shape, tolerance, false).map(|m| m.mesh)
    }

    fn measured_triangle_mesh(
        &self,
        shape: &Self::Shape,
        tolerance: &mitcad_model::exchange::MeshTolerance,
    ) -> Result<mitcad_model::exchange::TriangleMesh, KernelError> {
        mesh::triangle_mesh(shape, tolerance, true).map(|m| m.mesh)
    }

    // FreeCAD helices (mitcad#4; sweeps.rs).

    fn helix(
        &self,
        spec: &mitcad_model::HelixSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        sweeps::helix(spec)
    }

    // Segment crossings (the .f3d import's thread angles, mitcad#68;
    // analysis.rs).

    fn segment_crossings(
        &self,
        shape: &Self::Shape,
        from: Vec3,
        to: Vec3,
    ) -> Result<Vec<(f64, bool)>, KernelError> {
        let segment = [from[0], from[1], from[2], to[0], to[1], to[2]];
        let flat =
            analysis::ffi::analysis_segment_crossings(occt(shape)?, &segment).map_err(failed)?;
        Ok(flat
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[t, side]| (*t, *side < 0.0))
            .collect())
    }

    // Removed material (boolean.rs, mitcad#85).

    fn removed_material(
        &self,
        before: &Self::Shape,
        after: &Self::Shape,
        slack: f64,
    ) -> Result<Vec<Self::Shape>, KernelError> {
        occt(before)?;
        occt(after)?;
        let (before, after) = (before.clone(), after.clone());
        abandon::abandonable_boolean(move || {
            let result = boolean::ffi::removed_material(occt(&before)?, occt(&after)?, slack)
                .map_err(failed)?;
            Ok((0..result.piece_count()).map(|i| result.piece(i)).collect())
        })
    }

    // Near copies joined (boolean.rs, mitcad#88).

    fn join_near_copy(
        &self,
        body: &Self::Shape,
        copy: &Self::Shape,
        slack: f64,
    ) -> Result<Option<BooleanOutput<Self::Shape>>, KernelError> {
        occt(body)?;
        occt(copy)?;
        let (body, copy) = (body.clone(), copy.clone());
        abandon::abandonable_boolean(move || {
            let result =
                boolean::ffi::join_near_copy(occt(&body)?, occt(&copy)?, slack).map_err(failed)?;
            // Not a near copy: no piece and the body not touched.
            Ok(result.touched(0).then(|| BooleanOutput {
                pieces: boolean::pieces(&result),
                touched: vec![true],
            }))
        })
    }

    // Every face's and edge's geometry at once (the .f3d import's joint
    // sides, mitcad#87; datum.rs).

    fn face_geometries(
        &self,
        shape: &Self::Shape,
    ) -> Result<Vec<(Vec<String>, SurfaceGeometry)>, KernelError> {
        let faces = datum::ffi::datum_face_geometries(occt(shape)?).map_err(failed)?;
        Ok(faces
            .into_iter()
            .map(|f| (f.names, datum::surface(f.surface)))
            .collect())
    }

    fn edge_geometries(
        &self,
        shape: &Self::Shape,
    ) -> Result<Vec<(Option<String>, CurveGeometry)>, KernelError> {
        let edges = datum::ffi::datum_edge_geometries(occt(shape)?).map_err(failed)?;
        Ok(edges
            .into_iter()
            .map(|e| {
                (
                    (!e.name.is_empty()).then_some(e.name),
                    datum::curve(e.curve),
                )
            })
            .collect())
    }

    // Definitions evaluated in parallel (the .f3d import, mitcad#95): the
    // kernel holds no state; the geometry's state is per thread (its
    // cancellation scope) or behind locks.

    fn fork(&self) -> Option<Self> {
        Some(OcctKernel)
    }

    // A shape's validity (the `.ipt` import's replayed bodies, mitcad#60).

    fn is_valid(&self, shape: &Self::Shape) -> Result<bool, KernelError> {
        exchange::ffi::shape_is_valid(occt(shape)?).map_err(failed)
    }

    // An operation's new faces (the .f3d import's geometric check,
    // mitcad#138; analysis.rs).

    fn new_faces(
        &self,
        before: &[&Self::Shape],
        after: &Self::Shape,
        count: usize,
    ) -> Result<Vec<mitcad_model::NewFace>, KernelError> {
        let faces = analysis::ffi::analysis_new_faces(&*shape_list(before)?, occt(after)?, count)
            .map_err(failed)?;
        Ok(faces
            .into_iter()
            .map(|f| mitcad_model::NewFace {
                area: f.area,
                points: f.points.as_chunks::<3>().0.to_vec(),
            })
            .collect())
    }

    // Measures of other programs' integration (the FreeCAD import's
    // reference check, mitcad#139; query.rs).

    fn fixed_point_properties(&self, shape: &Self::Shape) -> Result<MassProperties, KernelError> {
        let props = query::ffi::fixed_point_properties(occt(shape)?).map_err(failed)?;
        Ok(MassProperties {
            volume: props.volume,
            area: props.area,
            center: props.center,
        })
    }

    fn signed_volume_about(&self, shape: &Self::Shape, at: [f64; 3]) -> Result<f64, KernelError> {
        query::ffi::signed_volume_about(occt(shape)?, at).map_err(failed)
    }

    fn vertex_mean(&self, shape: &Self::Shape) -> Result<Option<[f64; 3]>, KernelError> {
        let mean = query::ffi::vertex_mean(occt(shape)?).map_err(failed)?;
        Ok((mean.count > 0).then_some(mean.point))
    }

    // Sweeps along guide surfaces (mitcad#157; sweeps.rs).

    fn surface_sweep(
        &self,
        spec: &mitcad_model::SweepSpec<'_>,
        surfaces: &[mitcad_model::GuideSurface<'_, Self::Shape>],
    ) -> Result<Self::Shape, KernelError> {
        sweeps::surface_sweep(spec, surfaces)
    }

    // Shaded meshes of faces (USDZ export, mitcad#123; face_mesh.rs).

    fn face_meshes(
        &self,
        shape: &Self::Shape,
        tolerance: &mitcad_model::exchange::MeshTolerance,
    ) -> Result<mitcad_model::exchange::FaceMeshes, KernelError> {
        let mesh = face_mesh::ffi::face_meshes(
            occt(shape)?,
            tolerance.deviation,
            tolerance.angle,
            tolerance.face_triangles,
        )
        .map_err(failed)?;
        Ok(mitcad_model::exchange::FaceMeshes {
            vertices: mesh.vertices.as_chunks::<3>().0.to_vec(),
            normals: mesh.normals.as_chunks::<3>().0.to_vec(),
            triangles: mesh.triangles.as_chunks::<3>().0.to_vec(),
            face_triangles: mesh.face_triangles,
            uvs: mesh.uvs.as_chunks::<2>().0.to_vec(),
        })
    }

    // Crossings of several segments (the .f3d import's probes, mitcad#181;
    // analysis.rs).

    fn segments_crossings(
        &self,
        shape: &Self::Shape,
        segments: &[(Vec3, Vec3)],
    ) -> Result<Vec<Vec<(f64, bool)>>, KernelError> {
        let flat: Vec<f64> = segments
            .iter()
            .flat_map(|(from, to)| [from[0], from[1], from[2], to[0], to[1], to[2]])
            .collect();
        let out =
            analysis::ffi::analysis_segments_crossings(occt(shape)?, &flat).map_err(failed)?;
        let mut rest = out.as_slice();
        let mut all = Vec::with_capacity(segments.len());
        for _ in segments {
            let (&n, tail) = rest
                .split_first()
                .ok_or_else(|| KernelError::failed("segment crossings: short result"))?;
            let n = n as usize;
            if tail.len() < 2 * n {
                return Err(KernelError::failed("segment crossings: short result"));
            }
            all.push(
                tail[..2 * n]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|[t, side]| (*t, *side < 0.0))
                    .collect(),
            );
            rest = &tail[2 * n..];
        }
        Ok(all)
    }

    // The faces a run of features made (face_copy.rs).

    fn feature_changes(
        &self,
        before: &Self::Shape,
        after: &Self::Shape,
    ) -> Result<mitcad_model::FeatureChanges<Self::Shape>, KernelError> {
        let changes =
            face_copy::ffi::feature_changes(occt(before)?, occt(after)?).map_err(failed)?;
        Ok(mitcad_model::FeatureChanges {
            added: (0..changes.added_count())
                .map(|i| {
                    let seam = changes.added_seam(i);
                    mitcad_model::AddedMaterial {
                        solid: changes.added(i),
                        seam: (!seam.is_null()).then_some(seam),
                    }
                })
                .collect(),
            removed: (0..changes.removed_count())
                .map(|i| changes.removed(i))
                .collect(),
        })
    }

    fn supported_copies(
        &self,
        body: &Self::Shape,
        copies: &[(&Self::Shape, Option<&Self::Shape>)],
    ) -> Result<Vec<Option<Self::Shape>>, KernelError> {
        let mut solids = shape::ffi::new_shape_list();
        let mut seams = shape::ffi::new_shape_list();
        for (solid, seam) in copies {
            occt(solid)?;
            solids.pin_mut().push((*solid).clone());
            seams
                .pin_mut()
                .push(seam.map_or_else(SharedPtr::null, Clone::clone));
        }
        let parts =
            face_copy::ffi::supported_copies(occt(body)?, &solids, &seams).map_err(failed)?;
        Ok((0..parts.size())
            .map(|i| {
                let part = parts.at(i);
                (!part.is_null()).then_some(part)
            })
            .collect())
    }

    fn join_copied_pieces(
        &self,
        body: &Self::Shape,
        tools: &[&Self::Shape],
    ) -> Result<Option<Self::Shape>, KernelError> {
        boolean::with_tool(tools, body, |tools, body| {
            let joined = face_copy::ffi::join_copied_pieces(body, tools).map_err(failed)?;
            Ok((!joined.is_null()).then_some(joined))
        })
    }

    // Face boxes (the `.f3d` import's face lookups through a point,
    // mitcad#119; analysis.rs).

    fn face_boxes(&self, shape: &Self::Shape) -> Result<Vec<[Vec3; 2]>, KernelError> {
        let flat = analysis::ffi::analysis_face_boxes(occt(shape)?).map_err(failed)?;
        Ok(flat
            .as_chunks::<6>()
            .0
            .iter()
            .map(|b| [[b[0], b[1], b[2]], [b[3], b[4], b[5]]])
            .collect())
    }

    // Base features that adopt the shapes their data was written from
    // (mitcad#244; exchange.rs).

    fn adopt_shape(
        &self,
        feature: FeatureUid,
        shape: &Self::Shape,
        first_face: u32,
    ) -> Result<(Self::Shape, u32), KernelError> {
        let adopted = exchange::ffi::adopt_body(&feature.to_string(), occt(shape)?, first_face)
            .map_err(failed)?;
        let faces = u32::try_from(exchange::ffi::face_count(occt(&adopted)?))
            .map_err(|_| KernelError::failed("the body has too many faces"))?;
        Ok((adopted, faces))
    }

    // Tangent chains, for the hover (mitcad#290; tangent_chain.rs).

    fn tangent_chains(
        &self,
        shape: &Self::Shape,
        faces: bool,
    ) -> Result<Vec<Vec<String>>, KernelError> {
        let chains = tangent_chain::ffi::tangent_chains(occt(shape)?, faces).map_err(failed)?;
        Ok(chains.into_iter().map(|chain| chain.names).collect())
    }

    // Bodies from their boundaries and from triangles (the IFC import,
    // mitcad#273).

    fn boundary_body(
        &self,
        body: &mitcad_model::boundary::BoundaryBody,
    ) -> Result<(Self::Shape, mitcad_model::boundary::BoundaryReport), KernelError> {
        boundary::boundary_body(body)
    }

    fn triangle_body(
        &self,
        points: &[[f64; 3]],
        triangles: &[[u32; 3]],
    ) -> Result<Self::Shape, KernelError> {
        boundary::triangle_body(points, triangles)
    }

    // Contacts of a new Extrude's tool (mitcad#289; contact.rs).

    fn tool_contacts(
        &self,
        tool: &Self::Shape,
        bodies: &[&Self::Shape],
    ) -> Result<Vec<mitcad_model::ToolContact>, KernelError> {
        let list = shape_list(bodies)?;
        let contacts = contact::ffi::tool_contacts(occt(tool)?, &list).map_err(failed)?;
        Ok(contacts
            .into_iter()
            .map(|c| match c {
                2 => mitcad_model::ToolContact::Inside,
                1 => mitcad_model::ToolContact::Touches,
                _ => mitcad_model::ToolContact::Apart,
            })
            .collect())
    }

    // The volume a change makes from the faces it changed (the .ipt
    // import's change check, mitcad#235; analysis.rs).

    fn changed_volume(
        &self,
        before: &[&Self::Shape],
        after: &[&Self::Shape],
    ) -> Result<(f64, f64), KernelError> {
        let values =
            analysis::ffi::analysis_changed_volume(&*shape_list(before)?, &*shape_list(after)?)
                .map_err(failed)?;
        Ok((values[0], values[1]))
    }

    // Joins within a tolerance (mitcad#298; boolean.rs).

    fn join_within(
        &self,
        targets: &[&Self::Shape],
        tool: &Self::Shape,
        tolerance: f64,
    ) -> Result<BooleanOutput<Self::Shape>, KernelError> {
        boolean::output(targets, tool, move |targets, tool| {
            boolean::ffi::boolean_join_within(targets, tool, tolerance)
        })
    }

    // Cuts within a tolerance (mitcad#235; boolean.rs).

    fn cut_within(
        &self,
        targets: &[&Self::Shape],
        tool: &Self::Shape,
        tolerance: f64,
    ) -> Result<BooleanOutput<Self::Shape>, KernelError> {
        boolean::output(targets, tool, move |targets, tool| {
            boolean::ffi::boolean_cut_within(targets, tool, tolerance)
        })
    }

    // Several bodies cut at once (mitcad#8151): geometry's cut works on its
    // targets beside each other.

    fn cut_at_once(
        &self,
        targets: &[&Self::Shape],
        tool: &Self::Shape,
    ) -> Result<BooleanOutput<Self::Shape>, KernelError> {
        self.boolean(BooleanOp::Cut, targets, tool)
    }

    // BUILD: the face names of derived parts (mitcad#375; build.rs).

    fn rename_faces(
        &self,
        shape: &Self::Shape,
        prefix: &str,
        renames: &[(FaceName, FaceName)],
    ) -> Result<Self::Shape, KernelError> {
        let from: Vec<String> = renames.iter().map(|(f, _)| f.to_string()).collect();
        let to: Vec<String> = renames.iter().map(|(_, t)| t.to_string()).collect();
        build::ffi::rename_faces(occt(shape)?, prefix, &from, &to).map_err(failed)
    }

    // Section curves of sketches (mitcad#389).

    fn section_curves(
        &self,
        shape: &Self::Shape,
        face: Option<&FaceName>,
        plane: &DatumPlane,
    ) -> Result<Vec<mitcad_model::SectionCurve>, KernelError> {
        let name = face.map(ToString::to_string).unwrap_or_default();
        let pieces =
            sketch_ref::ffi::section_curves(occt(shape)?, &name, plane.origin, plane.normal())
                .map_err(failed)?;
        pieces
            .iter()
            .map(|p| {
                let faces = p
                    .faces
                    .iter()
                    .map(|f| {
                        f.parse::<FaceName>()
                            .map_err(|e| KernelError::failed(format!("face name {f}: {e}")))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(mitcad_model::SectionCurve {
                    curve: sketch_ref::curve(&p.curve),
                    faces,
                })
            })
            .collect()
    }

    // Unions within a tolerance (mitcad#397).

    fn unite_within(
        &self,
        shapes: &[&Self::Shape],
        tolerance: f64,
    ) -> Result<Self::Shape, KernelError> {
        boolean::of_list(shapes, move |list| {
            transform::ffi::unite_within(list, tolerance).map_err(failed)
        })
    }

    // Contact sets (mitcad#454; motion_contact.rs).

    fn overlap_volumes(
        &self,
        pairs: &[mitcad_model::PlacedPair<'_, Self::Shape>],
        tolerance: f64,
    ) -> Result<Vec<f64>, KernelError> {
        let mut list = shape::ffi::new_shape_list();
        let index = |shape: &Self::Shape,
                     list: &mut cxx::UniquePtr<shape::ffi::ShapeList>|
         -> Result<usize, KernelError> {
            occt(shape)?;
            let at = list.size();
            list.pin_mut().push(shape.clone());
            Ok(at)
        };
        let mut inputs = Vec::with_capacity(pairs.len());
        for pair in pairs {
            inputs.push(motion_contact::ffi::OverlapPair {
                a: index(pair.a, &mut list)?,
                a_placement: motion_contact::rows(&pair.a_placement),
                b: index(pair.b, &mut list)?,
                b_placement: motion_contact::rows(&pair.b_placement),
            });
        }
        motion_contact::ffi::overlap_volumes(&list, &inputs, tolerance).map_err(failed)
    }

    // Emboss: profiles wrapped onto cylinders (mitcad#458; emboss.rs).

    fn wrapped_emboss(
        &self,
        spec: &mitcad_model::EmbossWrapSpec<'_>,
    ) -> Result<Self::Shape, KernelError> {
        let regions: Vec<profile::ffi::Region> = spec.regions.iter().map(profile::region).collect();
        let wrap = emboss::ffi::EmbossWrap {
            axis_origin: spec.axis.origin,
            axis_direction: spec.axis.direction,
            radius: spec.radius,
            to_radius: spec.to_radius,
            half_angle: spec.half_angle,
            taper: spec.taper,
        };
        emboss::ffi::wrapped_emboss(
            &spec.feature.to_string(),
            &profile::frame(&spec.frame),
            &regions,
            &wrap,
        )
        .map_err(failed)
    }

    // Thin extrusions along chains of sketch curves (mitcad#463; extrude_curves.rs).

    fn extrude_curves(
        &self,
        spec: &ExtrudeFeatureSpec<'_, Self::Shape>,
        chains: &[Vec<mitcad_model::PathCurve>],
    ) -> Result<Self::Shape, KernelError> {
        extrude_curves::extrude_curves(spec, chains)
    }

    // Boundary Fill (mitcad#457; boundary_fill.rs).

    fn boundary_cells(
        &self,
        tools: &[&Self::Shape],
        points: &[Vec3],
    ) -> Result<Vec<mitcad_model::BoundaryCell<Self::Shape>>, KernelError> {
        let list = shape_list(tools)?;
        let flat: Vec<f64> = points.iter().flatten().copied().collect();
        let cells = boundary_fill::ffi::boundary_cells(&list, &flat).map_err(failed)?;
        Ok((0..cells.cell_count())
            .map(|i| mitcad_model::BoundaryCell {
                shape: cells.cell(i),
                holders: cells.cell_holders(i),
            })
            .collect())
    }

    fn boundary_regions(
        &self,
        feature: FeatureUid,
        tools: &[&Self::Shape],
        planes: &[DatumPlane],
        points: &[Vec3],
    ) -> Result<mitcad_model::BoundaryRegions<Self::Shape>, KernelError> {
        let list = shape_list(tools)?;
        let flat_planes: Vec<f64> = planes
            .iter()
            .flat_map(|p| {
                let n = p.normal();
                [
                    p.origin[0],
                    p.origin[1],
                    p.origin[2],
                    n[0],
                    n[1],
                    n[2],
                    p.x_axis[0],
                    p.x_axis[1],
                    p.x_axis[2],
                ]
            })
            .collect();
        let names: Vec<String> = (1..=planes.len())
            .map(|i| format!("{feature}:plane{i}"))
            .collect();
        let flat: Vec<f64> = points.iter().flatten().copied().collect();
        let found = boundary_fill::ffi::boundary_regions(&list, &flat_planes, &names, &flat)
            .map_err(failed)?;
        let triple = |xyz: Vec<f64>| -> Vec<Vec3> { xyz.as_chunks::<3>().0.to_vec() };
        let regions = (0..found.region_count())
            .map(|i| mitcad_model::BoundaryRegion {
                shape: found.region(i),
                point: triple(found.region_point(i))
                    .first()
                    .copied()
                    .unwrap_or([0.0; 3]),
            })
            .collect();
        let places = (0..found.place_count())
            .map(|i| match found.place_kind(i) {
                0 => mitcad_model::BoundaryPlace::Region(found.place_region(i)),
                1 => mitcad_model::BoundaryPlace::OnFace,
                _ => mitcad_model::BoundaryPlace::Open {
                    gap: triple(found.place_gap(i)),
                },
            })
            .collect();
        Ok(mitcad_model::BoundaryRegions { regions, places })
    }

    // Patch, Stitch and Thicken: surface bodies filled, sewn and made solid
    // (mitcad#456; surfaces.rs).

    fn patch_regions(
        &self,
        feature: FeatureUid,
        frame: &SketchFrame,
        regions: &[ProfileRegion],
    ) -> Result<Vec<Self::Shape>, KernelError> {
        let regions: Vec<profile::ffi::Region> = regions.iter().map(profile::region).collect();
        let list =
            surfaces::ffi::patch_regions(&feature.to_string(), &profile::frame(frame), &regions)
                .map_err(failed)?;
        Ok(shapes(&list))
    }

    fn open_boundaries(
        &self,
        shape: &Self::Shape,
    ) -> Result<Vec<mitcad_model::OpenBoundary>, KernelError> {
        surfaces::ffi::open_boundaries(occt(shape)?)
            .map_err(failed)?
            .into_iter()
            .map(surfaces::open_boundary)
            .collect()
    }

    fn patch_loop(
        &self,
        spec: &mitcad_model::PatchLoopSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        surfaces::ffi::patch_loop(
            &spec.feature.to_string(),
            occt(spec.body)?,
            &surfaces::patch_loop(spec),
            &surfaces::patch_curves(spec),
        )
        .map_err(failed)
    }

    fn stitch(&self, shapes: &[&Self::Shape], tolerance: f64) -> Result<Self::Shape, KernelError> {
        let mut list = shape::ffi::new_shape_list();
        for shape in shapes {
            occt(shape)?;
            list.pin_mut().push((*shape).clone());
        }
        surfaces::ffi::stitch(&list, tolerance).map_err(failed)
    }

    fn thicken(
        &self,
        feature: FeatureUid,
        shape: &Self::Shape,
        thickness: f64,
        symmetric: bool,
    ) -> Result<Self::Shape, KernelError> {
        // An offset of the surface, as a shell's (mitcad#1922).
        occt(shape)?;
        let shape = shape.clone();
        let feature = feature.to_string();
        abandon::abandonable(move || {
            surfaces::ffi::thicken(&feature, occt(&shape)?, thickness, symmetric).map_err(failed)
        })
    }

    fn faces_sheet(
        &self,
        shape: &Self::Shape,
        faces: &[FaceName],
    ) -> Result<Self::Shape, KernelError> {
        surfaces::ffi::faces_sheet(occt(shape)?, &face_names(faces)).map_err(failed)
    }

    // Surface modelling, surface sweeps (mitcad#455; surface_sweeps.rs).

    fn open_faces(
        &self,
        shape: &Self::Shape,
        feature: FeatureUid,
        roles: &[&str],
    ) -> Result<Self::Shape, KernelError> {
        let roles: Vec<String> = roles.iter().map(|r| (*r).to_owned()).collect();
        surface_sweeps::ffi::open_faces(occt(shape)?, &feature.to_string(), &roles).map_err(failed)
    }

    fn extrude_sheet(
        &self,
        spec: &ExtrudeFeatureSpec<'_, Self::Shape>,
        chains: &[Vec<mitcad_model::PathCurve>],
    ) -> Result<Self::Shape, KernelError> {
        let distance = |side: &mitcad_model::ExtrudeSide<Self::Shape>| match side.end {
            mitcad_model::SideEnd::Distance(d) if !side.leans() => Ok(d),
            mitcad_model::SideEnd::Distance(_) => Err(KernelError::Unsupported(
                "a taper on a surface extrusion of curves",
            )),
            mitcad_model::SideEnd::Target(_) | mitcad_model::SideEnd::Mirrored => Err(
                KernelError::Unsupported("a surface extrusion of curves up to an object"),
            ),
        };
        let one = distance(&spec.side1)?;
        let two = spec
            .side2
            .as_ref()
            .map(distance)
            .transpose()?
            .unwrap_or(0.0);
        let shift = match spec.start {
            mitcad_model::ExtrudeStart::Offset(offset) => spec.frame.normal().map(|v| v * offset),
            mitcad_model::ExtrudeStart::Object(_) => {
                return Err(KernelError::Unsupported(
                    "a surface extrusion of curves from an object",
                ));
            }
        };
        let (curves, counts) = surface_sweeps::chains(chains);
        surface_sweeps::ffi::extrude_sheet(
            &spec.feature.to_string(),
            &curves,
            &counts,
            &shift,
            &spec.direction,
            one,
            two,
        )
        .map_err(failed)
    }

    fn extrude_leaning_sheet(
        &self,
        spec: &ExtrudeFeatureSpec<'_, Self::Shape>,
        chains: &[Vec<mitcad_model::PathCurve>],
        lean: &mitcad_model::SheetLean,
    ) -> Result<Self::Shape, KernelError> {
        let side = |side: &mitcad_model::ExtrudeSide<Self::Shape>| match side.end {
            mitcad_model::SideEnd::Distance(_) if side.walls.is_some() => Err(
                KernelError::Unsupported("Taper Edges on a surface extrusion of curves"),
            ),
            mitcad_model::SideEnd::Distance(d) => Ok((d, side.taper)),
            // Mirrored goes beside a side up to an object alone.
            mitcad_model::SideEnd::Target(_) | mitcad_model::SideEnd::Mirrored => Err(
                KernelError::Unsupported("a surface extrusion of curves up to an object"),
            ),
        };
        let (one, taper_one) = side(&spec.side1)?;
        let (two, taper_two) = spec
            .side2
            .as_ref()
            .map(side)
            .transpose()?
            .unwrap_or((0.0, 0.0));
        let shift = match spec.start {
            mitcad_model::ExtrudeStart::Offset(offset) => spec.frame.normal().map(|v| v * offset),
            mitcad_model::ExtrudeStart::Object(_) => {
                return Err(KernelError::Unsupported(
                    "a surface extrusion of curves from an object",
                ));
            }
        };
        let (curves, counts) = surface_sweeps::chains(chains);
        surface_sweeps::ffi::extrude_leaning_sheet(
            &spec.feature.to_string(),
            &curves,
            &counts,
            &shift,
            &spec.direction,
            &[one, two],
            &[taper_one, taper_two],
            &lean.view,
            &lean.left,
        )
        .map_err(failed)
    }

    fn revolve_sheet(
        &self,
        spec: &RevolveSpec<'_, Self::Shape>,
        chains: &[Vec<mitcad_model::PathCurve>],
    ) -> Result<Self::Shape, KernelError> {
        if spec.target.is_some() {
            return Err(KernelError::Unsupported(
                "a surface revolution of curves up to an object",
            ));
        }
        let (curves, counts) = surface_sweeps::chains(chains);
        surface_sweeps::ffi::revolve_sheet(
            &spec.feature.to_string(),
            &curves,
            &counts,
            &spec.axis.origin,
            &spec.axis.direction,
            spec.angle1,
            spec.angle2.unwrap_or(0.0),
        )
        .map_err(failed)
    }

    fn sweep_sheet(
        &self,
        spec: &mitcad_model::SweepSpec<'_>,
        chains: &[Vec<mitcad_model::PathCurve>],
        surfaces: &[mitcad_model::GuideSurface<'_, Self::Shape>],
    ) -> Result<Self::Shape, KernelError> {
        surface_sweeps::sweep_sheet(spec, chains, surfaces)
    }

    fn loft_sheet(
        &self,
        feature: FeatureUid,
        sections: &[Vec<mitcad_model::PathCurve>],
        ruled: bool,
        closed: bool,
        merge_tangent_edges: bool,
    ) -> Result<Self::Shape, KernelError> {
        let (curves, counts) = surface_sweeps::chains(sections);
        // OCCT's loft does not look at its progress range (mitcad#1922).
        let feature = feature.to_string();
        abandon::abandonable(move || {
            surface_sweeps::ffi::loft_sheet(
                &feature,
                &curves,
                &counts,
                ruled,
                closed,
                merge_tangent_edges,
            )
            .map_err(failed)
        })
    }

    // Surface modelling: Offset Surface, Ruled Surface and Extend
    // (mitcad#455; surface_offsets.rs).

    fn offset_surface(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        faces: &[FaceName],
        distance: f64,
        chain: bool,
    ) -> Result<Self::Shape, KernelError> {
        // As a shell's (mitcad#1922).
        occt(body)?;
        let body = body.clone();
        let feature = feature.to_string();
        let faces = face_names(faces);
        abandon::abandonable(move || {
            surface_offsets::ffi::offset_surface(&feature, occt(&body)?, &faces, distance, chain)
                .map_err(failed)
        })
    }

    fn ruled_surface(
        &self,
        spec: &mitcad_model::RuledSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        surface_offsets::ffi::ruled_surface(
            &spec.feature.to_string(),
            occt(spec.body)?,
            &surface_offsets::ruled(spec),
        )
        .map_err(failed)
    }

    fn extend_surface(
        &self,
        body: &Self::Shape,
        edges: &[EdgeName],
        openings: &[mitcad_model::OpeningEdges<'_>],
        distance: f64,
        mode: mitcad_model::ExtendMode,
    ) -> Result<Self::Shape, KernelError> {
        surface_offsets::ffi::extend_surface(
            occt(body)?,
            &names(edges),
            &surface_offsets::openings(openings),
            distance,
            surface_offsets::extend_mode(mode),
        )
        .map_err(failed)
    }

    // Surface modelling: Trim, Untrim, Unstitch and Reverse Normal
    // (mitcad#455; surface_edits.rs).

    fn trim_surface(
        &self,
        spec: &mitcad_model::TrimSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        let plane = ToolInput::Plane {
            origin: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
        };
        let (input, chains, direction) = match &spec.tool {
            mitcad_model::TrimTool::Tool(input) => (input, &[][..], [0.0, 0.0, 1.0]),
            mitcad_model::TrimTool::Curves { chains, direction } => (&plane, *chains, *direction),
            // A curve feature's curve on the surface (mitcad#5358).
            mitcad_model::TrimTool::OnSurface { chains } => (&plane, *chains, [0.0, 0.0, 1.0]),
        };
        let tool = Tool::new(input)?;
        let (curves, counts) = surface_sweeps::chains(chains);
        let on_surface = matches!(spec.tool, mitcad_model::TrimTool::OnSurface { .. });
        let data = surface_edits::ffi::TrimData {
            by_curves: on_surface || matches!(spec.tool, mitcad_model::TrimTool::Curves { .. }),
            chains: counts,
            direction,
            extend: spec.extend,
            keep: spec.keep.iter().flatten().copied().collect(),
            keep_all: spec.keep_all,
            on_surface,
        };
        surface_edits::ffi::trim_surface(
            occt(spec.body)?,
            &tool.spec,
            &tool.shapes,
            &tool.frame,
            &tool.regions,
            &curves,
            &data,
        )
        .map_err(failed)
    }

    fn untrim_surface(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        face: &FaceName,
        holes: bool,
        outer: bool,
        in_place: bool,
    ) -> Result<Self::Shape, KernelError> {
        surface_edits::ffi::untrim_surface(
            &feature.to_string(),
            occt(body)?,
            &face.to_string(),
            holes,
            outer,
            in_place,
        )
        .map_err(failed)
    }

    fn unstitch(
        &self,
        body: &Self::Shape,
        faces: &[FaceName],
    ) -> Result<mitcad_model::Unstitched<Self::Shape>, KernelError> {
        let list = surface_edits::ffi::unstitch(occt(body)?, &face_names(faces)).map_err(failed)?;
        let mut all = shapes(&list).into_iter();
        let rest = all.next().filter(|s| !s.is_null());
        Ok((rest, all.collect()))
    }

    fn reverse_faces(
        &self,
        body: &Self::Shape,
        faces: &[FaceName],
    ) -> Result<Self::Shape, KernelError> {
        surface_edits::ffi::reverse_faces(occt(body)?, &face_names(faces)).map_err(failed)
    }

    // Plastic part features (mitcad#459; plastic.rs).

    fn rim_band(
        &self,
        spec: &mitcad_model::RimBandSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        let list = shape_list(&[spec.body])?;
        let band = plastic::ffi::RimBand {
            feature: spec.feature.to_string(),
            face: spec.face.to_string(),
            outside: spec.outside,
            width: spec.width,
            free: spec.free,
            start: spec.start,
            end: spec.end,
            tangent: spec.tangent,
            side_taper: spec.side_taper,
        };
        plastic::ffi::rim_band(&list, &band).map_err(failed)
    }

    // Surface modelling: Blend Surface, Boundary Surface, Match Surface and
    // Fair Surface (mitcad#455; surface_fills.rs).

    fn blend_surface(
        &self,
        spec: &mitcad_model::BlendSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        let list = shape_list(&[spec.from.edges.body, spec.to.edges.body])?;
        let end = |end: &mitcad_model::BlendEnd<'_, Self::Shape>, body| {
            surface_fills::ffi::BlendEndData {
                chain: surface_fills::chain(&end.edges, body),
                continuity: surface_fills::continuity(end.continuity),
                bulge: end.bulge,
            }
        };
        surface_fills::ffi::blend_surface(
            &spec.feature.to_string(),
            &list,
            &end(&spec.from, 0),
            &end(&spec.to, 1),
            spec.reverse_pairing,
        )
        .map_err(failed)
    }

    fn boundary_surface(
        &self,
        spec: &mitcad_model::BoundarySpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        use mitcad_model::BoundaryCurves;
        let (u, v, guides, fill) = match spec.curves {
            BoundaryCurves::Loop { boundary, guides } => (boundary, &[][..], guides, true),
            BoundaryCurves::Network { u, v } => (u, v, &[][..], false),
        };
        let mut bodies: Vec<&Self::Shape> = Vec::new();
        let mut pieces = Vec::new();
        let u = surface_fills::boundary_data(u, &mut bodies, &mut pieces);
        let v = surface_fills::boundary_data(v, &mut bodies, &mut pieces);
        let guides = surface_fills::boundary_data(guides, &mut bodies, &mut pieces);
        let list = shape_list(&bodies)?;
        surface_fills::ffi::boundary_surface(
            &spec.feature.to_string(),
            &list,
            &pieces,
            fill,
            &u,
            &v,
            &guides,
        )
        .map_err(failed)
    }

    fn match_surface(
        &self,
        body: &Self::Shape,
        face: Option<&FaceName>,
        target: &mitcad_model::BodyEdges<'_, Self::Shape>,
        continuity: mitcad_model::PatchContinuity,
    ) -> Result<Self::Shape, KernelError> {
        let list = shape_list(&[target.body])?;
        surface_fills::ffi::match_surface(
            occt(body)?,
            &face.map(ToString::to_string).unwrap_or_default(),
            &list,
            &surface_fills::chain(target, 0),
            surface_fills::continuity(continuity),
        )
        .map_err(failed)
    }

    fn fair_surface(
        &self,
        body: &Self::Shape,
        faces: &[FaceName],
        fairing: mitcad_model::Fairing,
    ) -> Result<Self::Shape, KernelError> {
        surface_fills::ffi::fair_surface(
            occt(body)?,
            &face_names(faces),
            fairing.strength,
            fairing.iterations,
            fairing.keep_edges,
            fairing.tolerance,
        )
        .map_err(failed)
    }

    // Drawings (mitcad#471; drawing.rs).

    fn project_view(
        &self,
        shapes: &[&Self::Shape],
        spec: &mitcad_model::drawing::ViewSpec,
    ) -> Result<mitcad_model::drawing::ViewProjection, KernelError> {
        // OCCT's hidden-line removal takes no progress range, and a large
        // view's takes minutes: a Cancel gives the call up (mitcad#1997, as
        // a fillet's, mitcad#1917), and the call then ends at the next of its
        // steps (mitcad#8169).
        let shapes: Vec<SharedPtr<Shape>> = shapes.iter().map(|s| (*s).clone()).collect();
        for shape in &shapes {
            occt(shape)?;
        }
        let view = drawing::view(spec);
        abandon::abandonable(move || {
            let refs: Vec<&SharedPtr<Shape>> = shapes.iter().collect();
            let list = shape_list(&refs)?;
            drawing::ffi::project_view(&list, &view)
                .map(|drawn| drawing::projection(&drawn))
                .map_err(failed)
        })
    }

    fn round_holes(
        &self,
        shape: &Self::Shape,
    ) -> Result<Vec<mitcad_model::drawing::RoundHole>, KernelError> {
        drawing::ffi::round_holes(occt(shape)?)
            .map(|holes| holes.iter().map(drawing::hole).collect())
            .map_err(failed)
    }

    // Gears: toothed profiles swept along their axis or ruled to an apex
    // (mitcad#472; gear.rs).

    fn gear_sweep(
        &self,
        spec: &mitcad_model::GearSweepSpec<'_>,
    ) -> Result<Self::Shape, KernelError> {
        let steps: Vec<gear::ffi::GearStep> = spec
            .steps
            .iter()
            .map(|s| gear::ffi::GearStep {
                length: s.length,
                twist: s.twist,
                shift: s.shift,
            })
            .collect();
        gear::ffi::gear_sweep(
            &spec.feature.to_string(),
            &profile::frame(&spec.frame),
            &gear::region_of(spec.loops),
            spec.turn,
            spec.start,
            &steps,
            spec.start_name,
            spec.end_name,
        )
        .map_err(failed)
    }

    fn gear_cone(&self, spec: &mitcad_model::GearConeSpec<'_>) -> Result<Self::Shape, KernelError> {
        gear::ffi::gear_cone(
            &spec.feature.to_string(),
            &profile::frame(&spec.frame),
            &gear::region_of(spec.loops),
            spec.apex,
            spec.scale,
            &gear::loop_of(spec.blank),
        )
        .map_err(failed)
    }

    fn gear_loft(&self, spec: &mitcad_model::GearLoftSpec<'_>) -> Result<Self::Shape, KernelError> {
        let frames: Vec<_> = spec
            .sections
            .iter()
            .map(|s| profile::frame(&s.frame))
            .collect();
        let regions: Vec<_> = spec
            .sections
            .iter()
            .map(|s| gear::region_of(&[s.outline.to_vec()]))
            .collect();
        gear::ffi::gear_loft(
            &spec.feature.to_string(),
            &frames,
            &regions,
            spec.start_name,
            spec.end_name,
        )
        .map_err(failed)
    }

    // Sketch text shaped by the model (mitcad#473; text.rs).

    fn font_source(
        &self,
        request: &mitcad_model::FontRequest<'_>,
    ) -> Result<mitcad_model::FontSource, KernelError> {
        text::font_source(request)
    }

    fn face_cone(
        &self,
        shape: &Self::Shape,
        face: &FaceName,
    ) -> Result<mitcad_model::ConeFace, KernelError> {
        let cone = emboss::ffi::face_cone(occt(shape)?, &face.to_string()).map_err(failed)?;
        Ok(mitcad_model::ConeFace {
            apex: cone.apex,
            axis: cone.axis,
            half_angle: cone.half_angle,
            internal: cone.internal,
        })
    }

    // Faces moved by a rigid motion (mitcad#343; move_faces.rs).

    fn move_faces(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        faces: &[FaceName],
        motion: &Transform,
    ) -> Result<Self::Shape, KernelError> {
        let affine = transform::ffi::Affine {
            linear: std::array::from_fn(|i| motion.linear[i / 3][i % 3]),
            translation: motion.translation,
        };
        // Its ways (the faces' rebuild, the region they sweep, the feature
        // they end, moved or trimmed) run steps of OCCT that ask nothing: the
        // rebuild, the checker, the intersections. Given up on a cancel only
        // (mitcad#8153): a large body's move may take minutes and still
        // computes.
        occt(body)?;
        let body = body.clone();
        let feature = feature.to_string();
        let faces = face_names(faces);
        abandon::abandonable_on_cancel(move || {
            move_faces::ffi::move_faces(&feature, occt(&body)?, &faces, &affine).map_err(failed)
        })
    }

    // A planar face of a body extruded as a profile (mitcad#535;
    // face_extrude.rs).

    fn extrude_face(
        &self,
        spec: &mitcad_model::FaceExtrudeSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        // A side's distance, or its target (mitcad#2033) with no distance.
        let mut bodies = profile_feature::Bodies::default();
        let mut end =
            |side: Option<&mitcad_model::SideEnd<Self::Shape>>| -> Result<_, KernelError> {
                Ok(match side {
                    None => (0.0, profile_feature::unset()),
                    Some(mitcad_model::SideEnd::Distance(d)) => (*d, profile_feature::unset()),
                    Some(mitcad_model::SideEnd::Target(b)) => {
                        (0.0, profile_feature::bound(b, &mut bodies)?)
                    }
                    // Side one mirrored (mitcad#6958).
                    Some(mitcad_model::SideEnd::Mirrored) => (0.0, profile_feature::mirrored()),
                })
            };
        let (side1, target1) = end(Some(&spec.side1))?;
        let (side2, target2) = end(spec.side2.as_ref())?;
        // Taper Edges (mitcad#3910).
        let (walls1_selected, wall_faces1, wall_tapers1) =
            profile_feature::wall_tapers(spec.walls1.as_deref());
        let (walls2_selected, wall_faces2, wall_tapers2) =
            profile_feature::wall_tapers(spec.walls2.as_deref());
        let extrusion = face_extrude::ffi::FaceExtrusion {
            reversed: spec.reversed,
            start: spec.start,
            side1,
            two_sides: spec.side2.is_some(),
            side2,
            has_direction: spec.direction.is_some(),
            direction: spec.direction.unwrap_or([0.0; 3]),
            taper1: spec.taper1,
            taper2: spec.taper2,
            walls1_selected,
            wall_faces1,
            wall_tapers1,
            walls2_selected,
            wall_faces2,
            wall_tapers2,
            profile_offset: spec.profile_offset,
            direction_by_offset: spec.direction_by_offset,
        };
        // A tapered face's call is given up on a cancel only, as a tapered
        // profile's (extrude_feature, mitcad#4673).
        let leans = extrusion.taper1 != 0.0
            || extrusion.taper2 != 0.0
            || extrusion
                .wall_tapers1
                .iter()
                .chain(&extrusion.wall_tapers2)
                .any(|taper| *taper != 0.0);
        occt(spec.body)?;
        let body = spec.body.clone();
        let feature = spec.feature.to_string();
        let face = spec.face.to_string();
        let key = spec.key.to_string();
        let call = move || {
            face_extrude::ffi::extrude_face(
                &feature,
                occt(&body)?,
                &face,
                &key,
                &extrusion,
                &target1,
                &target2,
                &bodies.list(),
            )
            .map_err(failed)
        };
        if leans {
            abandon::abandonable_on_cancel(call)
        } else {
            call()
        }
    }

    // A planar face of a body revolved as a profile (mitcad#539;
    // face_revolve.rs).

    fn revolve_face(
        &self,
        spec: &mitcad_model::FaceRevolveSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        let revolution = face_revolve::ffi::FaceRevolution {
            axis_origin: spec.axis.origin,
            axis_direction: spec.axis.direction,
            angle1: spec.angle1,
            two_sides: spec.angle2.is_some(),
            angle2: spec.angle2.unwrap_or(0.0),
        };
        // Up to an object (mitcad#5751).
        let mut bodies = profile_feature::Bodies::default();
        let target = match &spec.target {
            Some(t) => profile_feature::target(t, 0.0, &mut bodies)?,
            None => profile_feature::unset(),
        };
        face_revolve::ffi::revolve_face(
            &spec.feature.to_string(),
            occt(spec.body)?,
            &spec.face.to_string(),
            &spec.key.to_string(),
            &revolution,
            &target,
            &bodies.list(),
        )
        .map_err(failed)
    }

    // A planar face of a body swept along a path (mitcad#543; sweeps.rs).

    fn face_sweep(
        &self,
        spec: &mitcad_model::SweepSpec<'_>,
        face: &mitcad_model::sweeps::ProfileFace<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        sweeps::face_sweep(spec, face)
    }

    fn solid_count(&self, shape: &Self::Shape) -> Result<usize, KernelError> {
        Ok(query::ffi::solid_count(occt(shape)?))
    }

    // Boxes of single faces and edges (the faces and edges queries,
    // mitcad#714; query.rs).

    fn face_bounding_boxes(
        &self,
        shape: &Self::Shape,
        faces: &[usize],
    ) -> Result<Vec<Option<BoundingBox>>, KernelError> {
        let found =
            query::ffi::face_bounding_boxes(occt(shape)?, &item_indices(faces)?).map_err(failed)?;
        Ok(found.into_iter().map(item_box).collect())
    }

    fn edge_bounding_boxes(
        &self,
        shape: &Self::Shape,
        edges: &[usize],
    ) -> Result<Vec<Option<BoundingBox>>, KernelError> {
        let found =
            query::ffi::edge_bounding_boxes(occt(shape)?, &item_indices(edges)?).map_err(failed)?;
        Ok(found.into_iter().map(item_box).collect())
    }

    // The extended tool of a split or trim, for its preview (mitcad#712;
    // faceops.rs, geometry's split.hpp).

    fn extended_tool(
        &self,
        tool: &ToolInput<'_, Self::Shape>,
        extend: bool,
        bounds: &BoundingBox,
    ) -> Result<Self::Shape, KernelError> {
        let mut tool = Tool::new(tool)?;
        tool.spec.extend = extend;
        faceops::ffi::extended_tool(
            &tool.spec,
            &tool.shapes,
            &tool.frame,
            &tool.regions,
            bounds.min,
            bounds.max,
        )
        .map_err(failed)
    }

    // Crossing points of a sketch's Intersect (mitcad#736; sketch_ref.rs,
    // geometry's sketch_ref.hpp).

    fn section_points(
        &self,
        shape: &Self::Shape,
        edge: &EdgeName,
        plane: &DatumPlane,
    ) -> Result<Vec<[f64; 3]>, KernelError> {
        let found = sketch_ref::ffi::section_points(
            occt(shape)?,
            &edge.to_string(),
            plane.origin,
            plane.normal(),
        )
        .map_err(failed)?;
        Ok(found.chunks(3).map(|p| [p[0], p[1], p[2]]).collect())
    }

    // Features evaluated on worker threads (the recompute, mitcad#842): OCCT's
    // crash handlers on the thread, as on the import's workers.

    fn worker_thread<R>(&self, f: impl FnOnce() -> R) -> R {
        exchange::ffi::catch_occt_crashes();
        f()
    }

    // Warm opens from the result store (mitcad#858; display_mesh.rs).

    fn display_mesh_bytes(&self, shape: &Self::Shape) -> Result<Vec<u8>, KernelError> {
        let bytes = display_mesh::ffi::display_mesh_bytes(occt(shape)?).map_err(failed)?;
        Ok(bytes.as_bytes().to_vec())
    }

    fn restore_display_mesh(
        &self,
        shape: &Self::Shape,
        bytes: &[u8],
    ) -> Result<usize, KernelError> {
        let faces = display_mesh::ffi::restore_display_mesh(occt(shape)?, bytes).map_err(failed)?;
        Ok(usize::try_from(faces).unwrap_or(usize::MAX))
    }

    fn shape_unpacker(
        &self,
    ) -> Result<mitcad_model::kernel::ShapeUnpacker<Self::Shape>, KernelError> {
        Ok(mitcad_model::kernel::ShapeUnpacker {
            unpack: |bytes| persist::ffi::shape_from_bytes(bytes).map_err(failed),
            // Never read: a body's state holds it only until the shape is
            // made (and the kernel's operations refuse a null shape).
            stand_in: SharedPtr::null,
        })
    }

    // Feature inputs drawn where they were (mitcad#957; input_edges.rs,
    // geometry's input_edges.hpp).

    fn edge_polylines(
        &self,
        shape: &Self::Shape,
        edges: &[EdgeName],
        faces: &[FaceName],
        deflection: f64,
        angle: f64,
    ) -> Result<Vec<Vec<[f64; 3]>>, KernelError> {
        let lines = input_edges::ffi::edge_polylines(
            occt(shape)?,
            &names(edges),
            &face_names(faces),
            deflection,
            angle,
        )
        .map_err(failed)?;
        Ok(lines
            .into_iter()
            .map(|line| line.points.chunks(3).map(|p| [p[0], p[1], p[2]]).collect())
            .collect())
    }

    // Dogbones: relief cuts at a body's inside corners (mitcad#1011;
    // dogbone.rs, geometry's dogbone.hpp).

    fn dogbone_tool(
        &self,
        spec: &mitcad_model::kernel::DogboneSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        let dogbone = dogbone::ffi::Dogbone {
            feature: spec.feature.to_string(),
            edges: names(spec.edges),
            faces: face_names(spec.faces),
            axis: spec.axis,
            diameter: spec.diameter,
            extra: spec.extra,
            along_side: spec.kind == mitcad_model::kernel::DogboneKind::AlongSide,
        };
        dogbone::ffi::dogbone_tool(occt(spec.body)?, &dogbone).map_err(failed)
    }

    // Emboss by projection onto any face (mitcad#1091; emboss.rs).

    fn projected_emboss(
        &self,
        spec: &mitcad_model::kernel::EmbossProjectSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        let regions: Vec<profile::ffi::Region> = spec.regions.iter().map(profile::region).collect();
        let projection = emboss::ffi::EmbossProjection {
            direction: spec.direction,
            depth: spec.depth,
            taper: spec.taper,
        };
        emboss::ffi::projected_emboss(
            &spec.feature.to_string(),
            &profile::frame(&spec.frame),
            &regions,
            occt(spec.body)?,
            &spec.face.to_string(),
            &face_names(spec.more_faces),
            &projection,
        )
        .map_err(failed)
    }

    // Topology counts for Physical Properties (mitcad#1095; topology.rs).

    fn topology_counts(
        &self,
        shape: &Self::Shape,
    ) -> Result<mitcad_model::kernel::TopologyCounts, KernelError> {
        let counts = topology::ffi::topology_counts(occt(shape)?);
        Ok(mitcad_model::kernel::TopologyCounts {
            faces: counts.faces,
            edges: counts.edges,
            vertices: counts.vertices,
        })
    }

    // Model information (mitcad#1106).

    fn infos(&self, shape: &Self::Shape) -> Vec<String> {
        occt(shape).map_or_else(|_| Vec::new(), dressup::ffi::shape_infos)
    }

    // Outlines of faces seen along a direction: Project of a curved face
    // (mitcad#1265; face_outline.rs).

    fn face_outline(
        &self,
        shape: &Self::Shape,
        face: &FaceName,
        direction: [f64; 3],
    ) -> Result<Vec<mitcad_model::Curve3>, KernelError> {
        let curves = face_outline::ffi::face_outline(occt(shape)?, &face.to_string(), direction)
            .map_err(failed)?;
        Ok(curves.iter().map(face_outline::curve).collect())
    }

    // The outline of a whole body: Project of a body (mitcad#8213;
    // face_outline.rs).

    fn body_outline(
        &self,
        shape: &Self::Shape,
        direction: [f64; 3],
    ) -> Result<Vec<mitcad_model::Curve3>, KernelError> {
        let curves = face_outline::ffi::body_outline(occt(shape)?, direction).map_err(failed)?;
        Ok(curves.iter().map(face_outline::curve).collect())
    }

    // The assembly structure of STEP files (mitcad#1274; file_structure.rs).

    fn read_file_structure(
        &self,
        path: &str,
        options: &ReadOptions,
        keep_assembly: bool,
    ) -> Result<mitcad_model::exchange::FileRead<Self::Shape>, KernelError> {
        self.read_structure(path, options, keep_assembly, false)
            .map(|file| file.read)
    }

    fn read_annotated_file(
        &self,
        path: &str,
        options: &ReadOptions,
        keep_assembly: bool,
    ) -> Result<mitcad_model::step_annotations::AnnotatedFile<Self::Shape>, KernelError> {
        self.read_structure(path, options, keep_assembly, true)
    }

    // Repeated parts: bodies equal up to a rigid motion (mitcad#1277;
    // repeated_parts.rs).

    fn rigid_copies(
        &self,
        bodies: &[&Self::Shape],
        tolerance: f64,
    ) -> Result<Vec<mitcad_model::kernel::RigidCopy>, KernelError> {
        let list = shape_list(bodies)?;
        let copies = repeated_parts::ffi::rigid_copies(&list, tolerance).map_err(failed)?;
        Ok(copies
            .into_iter()
            .map(|copy| mitcad_model::kernel::RigidCopy {
                of: copy.of,
                transform: Transform {
                    linear: [
                        [copy.linear[0], copy.linear[1], copy.linear[2]],
                        [copy.linear[3], copy.linear[4], copy.linear[5]],
                        [copy.linear[6], copy.linear[7], copy.linear[8]],
                    ],
                    translation: copy.translation,
                },
            })
            .collect())
    }

    // Notice places (mitcad#1327; dressup.rs).

    fn note_places(&self, shape: &Self::Shape) -> Vec<Vec<mitcad_model::notice::NoticePlace>> {
        occt(shape).map_or_else(|_| Vec::new(), dressup::note_places)
    }

    // Intersection curves: two sketches' curves swept and crossed
    // (mitcad#1405; intersection_curve.rs).

    fn intersection_curves(
        &self,
        first: &[mitcad_model::PathCurve],
        first_direction: [f64; 3],
        second: &[mitcad_model::PathCurve],
        second_direction: [f64; 3],
    ) -> Result<Vec<mitcad_model::Curve3>, KernelError> {
        let first: Vec<sweeps::ffi::SweepCurve> = first.iter().map(sweeps::curve).collect();
        let second: Vec<sweeps::ffi::SweepCurve> = second.iter().map(sweeps::curve).collect();
        let curves = intersection_curve::ffi::intersection_curves(
            &first,
            first_direction,
            &second,
            second_direction,
        )
        .map_err(failed)?;
        Ok(curves.iter().map(intersection_curve::curve).collect())
    }

    // Sheet footprints (mitcad#1628).
    fn sheet_cylinder_footprint(
        &self,
        shape: &Self::Shape,
        chart: &mitcad_model::sheet::CylinderEmbedding,
        radius: f64,
        tolerance: f64,
    ) -> Result<Vec<Vec<mitcad_model::sheet::BoundedCurve2>>, KernelError> {
        sheet::cylinder_footprint(shape, chart, radius, tolerance)
    }

    // Body edges in a sketch's plane: every named edge at once (mitcad#1656).

    fn named_edge_curves(
        &self,
        shape: &Self::Shape,
    ) -> Result<Vec<(TopoName, mitcad_model::Curve3)>, KernelError> {
        let edges = sketch_ref::ffi::named_edge_curves(occt(shape)?).map_err(failed)?;
        Ok(edges
            .iter()
            .filter_map(|e| {
                Some((
                    e.name.parse::<TopoName>().ok()?,
                    sketch_ref::curve(&e.curve),
                ))
            })
            .collect())
    }

    // Narrow gaps between bodies that touch: their faces measured pair by
    // pair (mitcad#1672; print_gaps.rs).

    fn face_separations(
        &self,
        a: &Self::Shape,
        b: &Self::Shape,
        within: f64,
    ) -> Result<Vec<mitcad_model::kernel::FaceSeparation>, KernelError> {
        let found =
            print_gaps::ffi::face_separations(occt(a)?, occt(b)?, within).map_err(failed)?;
        Ok(found
            .iter()
            .map(|s| mitcad_model::kernel::FaceSeparation {
                face_a: s.face_a,
                face_b: s.face_b,
                distance: s.distance,
                on_a: s.on_a,
                on_b: s.on_b,
                normal_a: s.normal_a,
                normal_b: s.normal_b,
            })
            .collect())
    }

    // Flex: routes, the solids of sections that are not round and end
    // ports (mitcad#1713; flex.rs).

    fn flex_route(
        &self,
        spec: &mitcad_model::flex::FlexRouteSpec<'_, Self::Shape>,
    ) -> Result<mitcad_model::flex::FlexRoute, KernelError> {
        flex::route(spec)
    }

    fn flex_solid(
        &self,
        spec: &mitcad_model::flex::FlexSolidSpec<'_>,
    ) -> Result<Self::Shape, KernelError> {
        flex::solid(spec)
    }

    fn end_port(
        &self,
        shape: &Self::Shape,
        cap: &FaceName,
    ) -> Result<mitcad_model::flex::EndPort, KernelError> {
        flex::end_port(shape, cap)
    }

    // Curve tools: helical curves, sections of faces and bodies, and helices
    // of sketch curves (mitcad#1777; intersection_curve.rs, surface_sweeps.rs).

    fn helix_curve(
        &self,
        spec: &mitcad_model::kernel::HelixCurveSpec,
    ) -> Result<Vec<mitcad_model::Curve3>, KernelError> {
        let input = intersection_curve::ffi::HelixCurveInput {
            origin: spec.origin,
            direction: spec.direction,
            x_axis: spec.x_axis,
            radius: spec.radius,
            pitch: spec.pitch,
            revolutions: spec.revolutions,
            left_handed: spec.left_handed,
            growth: spec.growth,
        };
        let curves = intersection_curve::ffi::helix_curve(&input).map_err(failed)?;
        Ok(curves.iter().map(intersection_curve::curve).collect())
    }

    fn shape_section(
        &self,
        first: &[mitcad_model::kernel::SectionPart<'_, Self::Shape>],
        second: &[mitcad_model::kernel::SectionPart<'_, Self::Shape>],
    ) -> Result<Vec<mitcad_model::Curve3>, KernelError> {
        type Side = (
            cxx::UniquePtr<shape::ffi::ShapeList>,
            Vec<String>,
            Vec<usize>,
        );
        let side = |parts: &[mitcad_model::kernel::SectionPart<'_, Self::Shape>]| -> Result<Side, KernelError> {
            let mut list = shape::ffi::new_shape_list();
            let mut faces = Vec::new();
            let mut counts = Vec::with_capacity(parts.len());
            for part in parts {
                occt(part.shape)?;
                list.pin_mut().push(part.shape.clone());
                faces.extend(part.faces.iter().map(ToString::to_string));
                counts.push(part.faces.len());
            }
            Ok((list, faces, counts))
        };
        let (first_list, first_faces, first_counts) = side(first)?;
        let (second_list, second_faces, second_counts) = side(second)?;
        let curves = intersection_curve::ffi::shape_section(
            &first_list,
            &first_faces,
            &first_counts,
            &second_list,
            &second_faces,
            &second_counts,
        )
        .map_err(failed)?;
        Ok(curves.iter().map(intersection_curve::curve).collect())
    }

    fn helix_sheet(
        &self,
        spec: &mitcad_model::HelixSpec<'_, Self::Shape>,
        chains: &[Vec<mitcad_model::PathCurve>],
    ) -> Result<Self::Shape, KernelError> {
        if spec.freecad || spec.piece_shift != 0.0 {
            return Err(KernelError::Unsupported(
                "a surface helix of curves of another construction than MitCad's",
            ));
        }
        let (curves, counts) = surface_sweeps::chains(chains);
        let [x, y, z] = spec.origin;
        let [dx, dy, dz] = spec.direction;
        surface_sweeps::ffi::helix_sheet(
            &spec.feature.to_string(),
            &curves,
            &counts,
            &[x, y, z, dx, dy, dz],
            spec.pitch,
            spec.revolutions,
            spec.left_handed,
            spec.growth,
            &spec.ends,
        )
        .map_err(failed)
    }

    // Subdivision surfaces: Form bodies sewn from the patches of a control
    // cage's limit surface (mitcad#1757; form.rs).

    fn patch_body(
        &self,
        spec: &mitcad_model::kernel::PatchBodySpec<'_>,
    ) -> Result<Self::Shape, KernelError> {
        let patches: Vec<form::ffi::FormPatch> = spec.patches.iter().map(form::patch).collect();
        form::ffi::patch_body(&patches, spec.closed, spec.tolerance, spec.flat_as_planes)
            .map_err(failed)
    }

    // Fill Cavity: the empty spaces of a body below a cap plane
    // (mitcad#1818; fill_cavity.rs, geometry's fill_cavity.hpp).

    fn cavity_pieces(
        &self,
        spec: &mitcad_model::kernel::CavitySpec<'_, Self::Shape>,
    ) -> Result<Vec<Self::Shape>, KernelError> {
        let cavity = fill_cavity::ffi::Cavity {
            feature: spec.feature.to_string(),
            top: spec.top.to_string(),
            origin: spec.origin,
            x_axis: spec.x_axis,
            normal: spec.normal,
            min: spec.min,
            max: spec.max,
        };
        let list = fill_cavity::ffi::cavity_pieces(occt(spec.body)?, &cavity).map_err(failed)?;
        Ok(shapes(&list))
    }

    // Sketches on cylindrical and conical faces (mitcad#1768; emboss.rs).

    fn wrapped_curves(
        &self,
        spec: &mitcad_model::kernel::WrappedCurvesSpec<'_>,
    ) -> Result<Self::Shape, KernelError> {
        let curves: Vec<profile::ffi::Segment> = spec
            .curves
            .iter()
            .map(|c| profile::segment(c.name.clone(), &c.geometry))
            .collect();
        let wrap = emboss::ffi::EmbossWrap {
            axis_origin: spec.axis.origin,
            axis_direction: spec.axis.direction,
            radius: spec.radius,
            to_radius: spec.radius,
            half_angle: spec.half_angle,
            taper: 0.0,
        };
        emboss::ffi::wrapped_curves(
            &spec.feature.to_string(),
            &profile::frame(&spec.frame),
            &curves,
            &wrap,
            spec.inner,
            spec.outer,
        )
        .map_err(failed)
    }

    // Mesh bodies with texture coordinates (mitcad#1862; mesh.rs).

    fn textured_triangle_body(
        &self,
        points: &[[f64; 3]],
        triangles: &[[u32; 3]],
        uvs: &[[f64; 2]],
    ) -> Result<Self::Shape, KernelError> {
        if uvs.len() != points.len() {
            return Err(KernelError::failed(format!(
                "{} texture coordinates for {} points",
                uvs.len(),
                points.len()
            )));
        }
        mesh::ffi::mesh_from_textured_triangles(
            points.as_flattened(),
            triangles.as_flattened(),
            uvs.as_flattened(),
        )
        .map_err(failed)
    }

    // Press Pull continued Straight or Along the walls, tapered
    // (mitcad#1850; press_pull.rs).

    fn press_pull(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        faces: &[FaceName],
        spec: &mitcad_model::kernel::PressPullSpec,
    ) -> Result<Self::Shape, KernelError> {
        use mitcad_model::kernel::{PressPullRun, PressPullTaper};
        let (taper, taper_angle, end_scale) = match spec.taper {
            PressPullTaper::None => (press_pull::ffi::PressPullTaper::Untapered, 0.0, 1.0),
            PressPullTaper::Draft { angle } => (press_pull::ffi::PressPullTaper::Draft, angle, 1.0),
            PressPullTaper::Scale { end } => (press_pull::ffi::PressPullTaper::Scale, 0.0, end),
        };
        let params = press_pull::ffi::PressPullParams {
            run: match spec.run {
                PressPullRun::Straight => press_pull::ffi::PressPullRun::Straight,
                PressPullRun::Along => press_pull::ffi::PressPullRun::Along,
            },
            distance: spec.distance,
            taper,
            taper_angle,
            end_scale,
        };
        press_pull::ffi::press_pull(
            &feature.to_string(),
            occt(body)?,
            &face_names(faces),
            &params,
        )
        .map_err(failed)
    }

    fn face_run(
        &self,
        body: &Self::Shape,
        face: &FaceName,
    ) -> Result<mitcad_model::kernel::FaceRun, KernelError> {
        use mitcad_model::kernel::{FaceAlong, FaceRun};
        let run = press_pull::ffi::face_run(occt(body)?, &face.to_string()).map_err(failed)?;
        let along = match run.along {
            press_pull::ffi::FaceAlong::Straight => FaceAlong::Straight {
                direction: run.direction,
            },
            press_pull::ffi::FaceAlong::Turn => FaceAlong::Turn {
                origin: run.axis_origin,
                axis: run.axis_direction,
                radius: run.radius,
            },
            _ => FaceAlong::Refused { error: run.refusal },
        };
        Ok(FaceRun {
            centre: run.centre,
            normal: run.normal,
            reach: run.reach,
            along,
        })
    }

    // Faces and edges stored as other types read as what they are
    // (mitcad#1863; datum.rs).

    fn recognised_face_geometries(
        &self,
        shape: &Self::Shape,
        faces: &[usize],
    ) -> Result<Vec<SurfaceGeometry>, KernelError> {
        let found =
            datum::ffi::datum_recognised_face_geometries(occt(shape)?, &item_indices(faces)?)
                .map_err(failed)?;
        Ok(found.into_iter().map(datum::surface).collect())
    }

    fn recognised_edge_geometries(
        &self,
        shape: &Self::Shape,
        edges: &[usize],
    ) -> Result<Vec<CurveGeometry>, KernelError> {
        let found =
            datum::ffi::datum_recognised_edge_geometries(occt(shape)?, &item_indices(edges)?)
                .map_err(failed)?;
        Ok(found.into_iter().map(datum::curve).collect())
    }

    // Remarks: what the panel points out while it is open (mitcad#1914;
    // dressup.rs).

    fn remarks(
        &self,
        shape: &Self::Shape,
    ) -> Vec<(String, Vec<mitcad_model::notice::NoticePlace>)> {
        occt(shape).map_or_else(|_| Vec::new(), dressup::remarks)
    }

    // STEP files of a design's component tree (mitcad#1915; step_tree.rs).

    fn write_step_tree(
        &self,
        path: &str,
        tree: &mitcad_model::exchange::ExportTree<'_, Self::Shape>,
        options: &ExportOptions,
    ) -> Result<Vec<mitcad_model::step_annotations::Unwritten>, KernelError> {
        use mitcad_model::step_annotations::{Unwritten, UnwrittenReason};
        use step_tree::ffi::{
            TreeBody, TreeDefinition, TreeInstance, TreePlacement, TreeUnit, TreeView,
        };
        // Only STEP has component trees (the model asks for STEP alone).
        if options.format != ExportFormat::Step {
            return Err(KernelError::Unsupported("STEP component trees"));
        }
        let placement = |transform: &Transform, name: &str| TreePlacement {
            rotation: std::array::from_fn(|i| transform.linear[i / 3][i % 3]),
            translation: transform.translation,
            name: name.to_owned(),
        };
        let mut list = shape::ffi::new_shape_list();
        let mut bodies = Vec::new();
        let mut annotations = step_annotations::ffi::new_annotation_list();
        let mut definitions = Vec::with_capacity(tree.definitions.len());
        for definition in &tree.definitions {
            let first_body = bodies.len();
            let first_annotation = step_annotations::ffi::annotation_count(&annotations);
            for annotation in &definition.annotations {
                step_annotations::ffi::push_annotation(
                    annotations.pin_mut(),
                    &step_annotations::to_bridge(annotation),
                )
                .map_err(failed)?;
            }
            for body in &definition.bodies {
                occt(body.shape)?;
                list.pin_mut().push(body.shape.clone());
                bodies.push(TreeBody {
                    name: body.name.to_owned(),
                    has_color: body.color.is_some(),
                    color: body.color.unwrap_or_default(),
                    placements: body
                        .placements
                        .iter()
                        .map(|p| placement(&p.transform, &p.name))
                        .collect(),
                    face_colors: body
                        .face_colors
                        .iter()
                        .map(|f| step_tree::ffi::TreeFaceColor {
                            face: f.face,
                            color: f.color,
                        })
                        .collect(),
                });
            }
            definitions.push(TreeDefinition {
                name: definition.name.clone(),
                first_body,
                body_count: definition.bodies.len(),
                instances: definition
                    .instances
                    .iter()
                    .map(|i| TreeInstance {
                        definition: i.definition,
                        placement: placement(&i.transform, &i.name),
                    })
                    .collect(),
                body_product: definition.body_product,
                first_annotation,
                annotation_count: definition.annotations.len(),
            });
        }
        let views: Vec<TreeView> = tree
            .views
            .iter()
            .map(|view| TreeView {
                name: view.name.clone(),
                eye: view.eye,
                target: view.target,
                up: view.up,
                height: view.height,
                annotations: view.annotations.clone(),
            })
            .collect();
        let unit = match options.unit {
            LengthUnit::Millimeter => TreeUnit::Millimeter,
            LengthUnit::Centimeter => TreeUnit::Centimeter,
            LengthUnit::Meter => TreeUnit::Meter,
            LengthUnit::Inch => TreeUnit::Inch,
            LengthUnit::Foot => TreeUnit::Foot,
        };
        let unwritten = step_tree::ffi::write_step_tree(
            path,
            &list,
            &bodies,
            &definitions,
            &annotations,
            &views,
            options.step_schema == StepSchema::Ap242,
            unit,
        )
        .map_err(failed)?;
        Ok(unwritten
            .into_iter()
            .map(|one| Unwritten {
                definition: one.definition,
                annotation: one.annotation,
                reason: match one.reason {
                    0 => UnwrittenReason::PickNotWritten,
                    1 => UnwrittenReason::SeveralParts,
                    2 => UnwrittenReason::DatumMissing,
                    _ => UnwrittenReason::KindUnknown,
                },
                picture: one.picture,
            })
            .collect())
    }

    // Silhouettes of curved faces on drawings' views (mitcad#1909;
    // face_outline.rs).

    fn face_silhouettes(
        &self,
        shape: &Self::Shape,
        face: &FaceName,
        direction: [f64; 3],
    ) -> Result<Vec<mitcad_model::Curve3>, KernelError> {
        let name = face.to_string();
        let curves =
            face_outline::ffi::face_silhouettes(occt(shape)?, &name, direction).map_err(failed)?;
        Ok(curves.iter().map(face_outline::curve).collect())
    }

    // Flex drape: a Flex item let hang, its chain and its nodes
    // (mitcad#1713; flex_drape.rs).

    fn flex_drape_step(
        &self,
        spec: &mitcad_model::flex_drape::DrapeStepSpec<'_, Self::Shape>,
    ) -> Result<mitcad_model::flex_drape::DrapeStep, KernelError> {
        flex_drape::step(spec)
    }

    fn flex_drape_nodes(
        &self,
        spec: &mitcad_model::flex_drape::DrapeNodesSpec<'_, Self::Shape>,
    ) -> Result<mitcad_model::flex_drape::DrapeNodes, KernelError> {
        flex_drape::nodes(spec)
    }

    // Many shapes' boxes at once (mitcad#1997; query.rs).

    fn bounding_boxes(
        &self,
        shapes: &[&Self::Shape],
    ) -> Result<Vec<Option<BoundingBox>>, KernelError> {
        let list = shape_list(shapes)?;
        let boxes = query::ffi::bounding_boxes(&list).map_err(failed)?;
        Ok(boxes.into_iter().map(item_box).collect())
    }

    fn placed_bounding_box(
        &self,
        shape: &Self::Shape,
        placement: &Transform,
    ) -> Result<Option<BoundingBox>, KernelError> {
        let linear = std::array::from_fn(|i| placement.linear[i / 3][i % 3]);
        query::ffi::placed_bounding_box(occt(shape)?, linear, placement.translation)
            .map(item_box)
            .map_err(failed)
    }

    fn measure_ahead(
        &self,
        items: &[(&Self::Shape, Transform)],
        boxes: bool,
    ) -> Result<(), KernelError> {
        let shapes: Vec<&Self::Shape> = items.iter().map(|(shape, _)| *shape).collect();
        let turns: Vec<f64> = items
            .iter()
            .flat_map(|(_, placement)| placement.linear.into_iter().flatten())
            .collect();
        let list = shape_list(&shapes)?;
        analysis::ffi::analysis_measure_ahead(&list, &turns, boxes).map_err(failed)
    }

    // Many shapes placed at once (mitcad#2021; transform.rs).

    fn transform_shapes(
        &self,
        shapes: &[(&Self::Shape, &Transform)],
    ) -> Result<Vec<Self::Shape>, KernelError> {
        let refs: Vec<&Self::Shape> = shapes.iter().map(|(shape, _)| *shape).collect();
        let list = shape_list(&refs)?;
        let maps: Vec<transform::ffi::Affine> = shapes
            .iter()
            .map(|(_, map)| transform::ffi::Affine {
                linear: std::array::from_fn(|i| map.linear[i / 3][i % 3]),
                translation: map.translation,
            })
            .collect();
        let mapped = transform::ffi::transform_shapes(&list, &maps).map_err(failed)?;
        Ok((0..mapped.size()).map(|i| mapped.at(i)).collect())
    }

    // Surface groups of faces for model_render's edges (mitcad#2148;
    // surface_groups.rs).

    fn face_surface_groups(&self, shape: &Self::Shape) -> Result<Vec<u32>, KernelError> {
        surface_groups::ffi::face_surface_groups(occt(shape)?).map_err(failed)
    }

    // Point Cloud Deviation: closest points on a body's faces (mitcad#2240;
    // point_clouds.rs).

    fn boundary_nearest(
        &self,
        shape: &Self::Shape,
        faces: &[FaceName],
        points: &[Vec3],
    ) -> Result<Vec<(f64, Vec3)>, KernelError> {
        let flat: Vec<f64> = points.iter().flatten().copied().collect();
        let found = point_clouds::ffi::boundary_nearest(occt(shape)?, &face_names(faces), &flat)
            .map_err(failed)?;
        Ok(found
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| (c[0], [c[1], c[2], c[3]]))
            .collect())
    }

    // Curves of free edges: a loft's section of a surface body's free
    // edges (mitcad#2395; sketch_ref.rs, geometry's surface_offsets.hpp).

    fn opening_curves(
        &self,
        shape: &Self::Shape,
        opening: &mitcad_model::OpeningEdges<'_>,
    ) -> Result<Vec<mitcad_model::surface_modelling::FreeEdgeCurve>, KernelError> {
        let faces: Vec<String> = opening.faces.iter().map(ToString::to_string).collect();
        let at: Vec<f64> = opening.at.iter().flatten().copied().collect();
        let index = i32::try_from(opening.index)
            .map_err(|_| KernelError::failed(format!("no opening {}", opening.index)))?;
        let found =
            sketch_ref::ffi::opening_curves(occt(shape)?, index, &faces, &at).map_err(failed)?;
        found
            .iter()
            .map(|p| {
                let face = match p.faces.first() {
                    Some(f) => Some(
                        f.parse::<FaceName>()
                            .map_err(|e| KernelError::failed(format!("face name {f}: {e}")))?,
                    ),
                    None => None,
                };
                Ok(mitcad_model::surface_modelling::FreeEdgeCurve {
                    curve: sketch_ref::curve(&p.curve),
                    face,
                })
            })
            .collect()
    }

    // Triangle meshes with their faces: the colours of faces coloured on
    // their own in 3MF files (mitcad#2385; mesh.rs).

    fn triangle_mesh_faces(
        &self,
        shape: &Self::Shape,
        tolerance: &mitcad_model::exchange::MeshTolerance,
    ) -> Result<mitcad_model::exchange::FacedTriangleMesh, KernelError> {
        mesh::triangle_mesh(shape, tolerance, false)
    }

    fn measured_triangle_mesh_faces(
        &self,
        shape: &Self::Shape,
        tolerance: &mitcad_model::exchange::MeshTolerance,
    ) -> Result<mitcad_model::exchange::FacedTriangleMesh, KernelError> {
        mesh::triangle_mesh(shape, tolerance, true)
    }

    // Curved sheet faces developed (mitcad#2435).
    fn sheet_face_development(
        &self,
        shape: &Self::Shape,
        faces: &[FaceName],
        neutral_depth: f64,
        thickness: f64,
    ) -> Result<mitcad_model::sheet::SheetFaceDevelopment, KernelError> {
        sheet::face_development(shape, faces, neutral_depth, thickness)
    }

    fn face_bending(
        &self,
        shape: &Self::Shape,
        face: &FaceName,
    ) -> Result<mitcad_model::sheet::FaceBending, KernelError> {
        sheet::face_bending(shape, face)
    }

    // Minimum Radius: the largest curvature of each face (mitcad#2518;
    // min_radius.rs).

    fn face_curvatures(
        &self,
        shape: &Self::Shape,
        faces: &[FaceName],
    ) -> Result<Vec<mitcad_model::kernel::FaceCurvature>, KernelError> {
        let found =
            min_radius::ffi::face_curvatures(occt(shape)?, &face_names(faces)).map_err(failed)?;
        Ok(found
            .into_iter()
            .map(|f| mitcad_model::kernel::FaceCurvature {
                face: f.face,
                curvature: f.curvature,
                at: f.at,
            })
            .collect())
    }

    // Isoparametric curves of faces (mitcad#2522; intersection_curve.rs).

    fn iso_curves(
        &self,
        shape: &Self::Shape,
        face: &FaceName,
        held: mitcad_model::kernel::IsoParameter,
        place: &mitcad_model::kernel::IsoPlace,
    ) -> Result<Vec<mitcad_model::kernel::IsoCurve>, KernelError> {
        use mitcad_model::kernel::{IsoCurve, IsoParameter, IsoPlace};
        let (fractions, through): (&[f64], Vec<f64>) = match place {
            IsoPlace::Fractions(fractions) => (fractions, Vec::new()),
            IsoPlace::Through(point) => (&[], point.to_vec()),
        };
        let mut index = Vec::new();
        let pieces = intersection_curve::ffi::iso_curves(
            occt(shape)?,
            &face.to_string(),
            held == IsoParameter::U,
            fractions,
            &through,
            &mut index,
        )
        .map_err(failed)?;
        let mut curves: Vec<IsoCurve> = Vec::new();
        for (piece, &curve) in pieces.iter().zip(index.iter()) {
            while curves.len() <= curve {
                curves.push(IsoCurve { pieces: Vec::new() });
            }
            curves[curve].pieces.push(intersection_curve::curve(piece));
        }
        Ok(curves)
    }

    // Sheet faces sampled for an approximate development by triangulation
    // (mitcad#2442; sheet_grid.rs).

    fn sheet_face_grid(
        &self,
        shape: &Self::Shape,
        face: &FaceName,
        columns: usize,
        rows: usize,
        edge_steps: usize,
    ) -> Result<Vec<mitcad_model::kernel::SheetFaceGrid>, KernelError> {
        use mitcad_model::kernel::{SheetFaceEdge, SheetFaceGrid, SheetFaceWire};
        let pieces = sheet_grid::ffi::sheet_face_grid(
            occt(shape)?,
            &face.to_string(),
            columns,
            rows,
            edge_steps,
        )
        .map_err(failed)?;
        let triples = |values: &[f64]| -> Vec<[f64; 3]> { values.as_chunks::<3>().0.to_vec() };
        let pairs = |values: &[f64]| -> Vec<[f64; 2]> { values.as_chunks::<2>().0.to_vec() };
        Ok(pieces
            .iter()
            .map(|grid| SheetFaceGrid {
                columns,
                rows,
                points: triples(&grid.points),
                normals: triples(&grid.normals),
                area: grid.area,
                wires: grid
                    .wires
                    .iter()
                    .map(|wire| SheetFaceWire {
                        outer: wire.outer,
                        edges: wire
                            .edges
                            .iter()
                            .map(|edge| SheetFaceEdge {
                                cells: pairs(&edge.cells),
                                points: triples(&edge.points),
                                normals: triples(&edge.normals),
                            })
                            .collect(),
                    })
                    .collect(),
            })
            .collect())
    }

    // Continuity Analysis: the continuity across a body's edges
    // (mitcad#2521; edge_continuity.rs).

    fn edge_continuity(
        &self,
        shape: &Self::Shape,
        edges: &[EdgeName],
        faces: &[FaceName],
        spec: &mitcad_model::kernel::ContinuitySpec,
    ) -> Result<Vec<mitcad_model::kernel::EdgeContinuity>, KernelError> {
        use mitcad_model::kernel::{ContinuityClass, EdgeContinuity, EdgeSides};
        let params = edge_continuity::ffi::ContinuityParams {
            samples: u32::try_from(spec.samples.clamp(1, 1000)).unwrap_or(1000),
            gap: spec.gap,
            angle: spec.angle,
            curvature: spec.curvature,
        };
        let found = edge_continuity::ffi::edge_continuity(
            occt(shape)?,
            &names(edges),
            &face_names(faces),
            &params,
        )
        .map_err(failed)?;
        Ok(found
            .into_iter()
            .map(|edge| EdgeContinuity {
                name: edge.name,
                sides: match edge.sides {
                    0 => EdgeSides::Shared,
                    1 => EdgeSides::Seam,
                    _ => EdgeSides::Open,
                },
                class: match edge.reached {
                    0 => ContinuityClass::None,
                    1 => ContinuityClass::G0,
                    2 => ContinuityClass::G1,
                    3 => ContinuityClass::G2,
                    _ => ContinuityClass::Unmeasured,
                },
                samples: edge.samples as usize,
                gap: edge.gap,
                angle: edge.angle,
                curvature: edge.curvature,
                curvature_share: edge.curvature_share,
                gap_at: edge.gap_at,
                angle_at: edge.angle_at,
                curvature_at: edge.curvature_at,
                points: edge.points.as_chunks::<3>().0.to_vec(),
            })
            .collect())
    }

    // Surface quality analyses: curvature at a face mesh's vertices and the
    // faces' iso curves (mitcad#2517; surface_quality.rs).

    fn surface_samples(
        &self,
        shape: &Self::Shape,
        faces: &[FaceName],
        tolerance: &mitcad_model::exchange::MeshTolerance,
    ) -> Result<mitcad_model::surface_quality::SurfaceSamples, KernelError> {
        let mesh = surface_quality::ffi::surface_samples(
            occt(shape)?,
            &face_names(faces),
            tolerance.deviation,
            tolerance.angle,
            tolerance.face_triangles,
        )
        .map_err(failed)?;
        Ok(mitcad_model::surface_quality::SurfaceSamples {
            vertices: mesh.vertices.as_chunks::<3>().0.to_vec(),
            normals: mesh.normals.as_chunks::<3>().0.to_vec(),
            curvatures: mesh.curvatures.as_chunks::<2>().0.to_vec(),
            triangles: mesh.triangles.as_chunks::<3>().0.to_vec(),
            face_triangles: mesh.face_triangles,
        })
    }

    fn face_isocurves(
        &self,
        shape: &Self::Shape,
        faces: &[FaceName],
        count: u32,
        deviation: f64,
    ) -> Result<Vec<mitcad_model::surface_quality::IsoCurve>, KernelError> {
        let set = surface_quality::ffi::face_isocurves(
            occt(shape)?,
            &face_names(faces),
            count,
            deviation,
        )
        .map_err(failed)?;
        let points = set.points.as_chunks::<3>().0;
        let normals = set.normals.as_chunks::<3>().0;
        let mut start = 0usize;
        let mut curves = Vec::with_capacity(set.counts.len());
        for (i, &count) in set.counts.iter().enumerate() {
            let end = start + count as usize;
            if end > points.len() || end > normals.len() || end > set.curvatures.len() {
                return Err(KernelError::failed("the iso curves came back short"));
            }
            curves.push(mitcad_model::surface_quality::IsoCurve {
                face: set.faces[i],
                along_u: set.along_u[i] != 0,
                at: set.at[i],
                points: points[start..end].to_vec(),
                normals: normals[start..end].to_vec(),
                curvatures: set.curvatures[start..end].to_vec(),
            });
            start = end;
        }
        Ok(curves)
    }

    // Vertices by place for Replace Component (mitcad#2677).

    fn vertex_positions(
        &self,
        shape: &Self::Shape,
    ) -> Result<Vec<(Option<String>, Vec3)>, KernelError> {
        let vertices = datum::ffi::datum_vertex_points(occt(shape)?).map_err(failed)?;
        Ok(vertices
            .into_iter()
            .map(|v| ((!v.name.is_empty()).then_some(v.name), v.point))
            .collect())
    }

    // Midsurface: the mid-surface of a thin-walled solid (mitcad#2643;
    // midsurface.rs).

    fn midsurface(
        &self,
        feature: FeatureUid,
        shape: &Self::Shape,
        pairs: &[(FaceName, FaceName)],
    ) -> Result<mitcad_model::kernel::Midsurface<Self::Shape>, KernelError> {
        occt(shape)?;
        let body = shape.clone();
        let feature = feature.to_string();
        let firsts: Vec<String> = pairs.iter().map(|(one, _)| one.to_string()).collect();
        let seconds: Vec<String> = pairs.iter().map(|(_, other)| other.to_string()).collect();
        let (made, info) = abandon::abandonable(move || {
            let made = midsurface::ffi::midsurface(&feature, occt(&body)?, &firsts, &seconds)
                .map_err(failed)?;
            Ok((made.shape(), made.info()))
        })?;
        if made.is_null() {
            return Err(KernelError::failed("the midsurface made no shape"));
        }
        Ok(mitcad_model::kernel::Midsurface {
            shape: made,
            patches: info
                .patches
                .into_iter()
                .map(|patch| mitcad_model::kernel::MidsurfacePatch {
                    face: patch.face,
                    first: patch.first,
                    second: patch.second,
                    thickness: patch.thickness,
                    min_thickness: patch.min_thickness,
                    max_thickness: patch.max_thickness,
                    area: patch.area,
                })
                .collect(),
            unmatched: info.unmatched,
            unmatched_pairs: info.unmatched_pairs as usize,
        })
    }

    // Solid offsets: a Combine cut's clearance grows its tools
    // (mitcad#2928; solid_offset.rs).
    fn offset_solid(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        distance: f64,
    ) -> Result<Self::Shape, KernelError> {
        // As a shell's (mitcad#1922).
        occt(body)?;
        let body = body.clone();
        let feature = feature.to_string();
        abandon::abandonable(move || {
            solid_offset::ffi::offset_solid(&feature, occt(&body)?, distance).map_err(failed)
        })
    }

    fn insertion_prism(
        &self,
        feature: FeatureUid,
        part: &Self::Shape,
        axis_at: [f64; 3],
        direction: [f64; 3],
        travel: f64,
        from_back: bool,
    ) -> Result<(Self::Shape, bool), KernelError> {
        occt(part)?;
        let part = part.clone();
        let feature = feature.to_string();
        abandon::abandonable(move || {
            let mut axis_covers_silhouette = false;
            let shape = solid_offset::ffi::insertion_prism(
                &feature,
                occt(&part)?,
                axis_at,
                direction,
                travel,
                from_back,
                &mut axis_covers_silhouette,
            )
            .map_err(failed)?;
            Ok((shape, axis_covers_silhouette))
        })
    }

    // What a shape's validity check finds (Convert Mesh's refusal of an
    // invalid solid, mitcad#3085).
    fn validity_problems(&self, shape: &Self::Shape) -> Result<Vec<String>, KernelError> {
        exchange::ffi::shape_validity_problems(occt(shape)?).map_err(failed)
    }

    // Check Geometry: what is wrong with a body's B-rep (mitcad#3113;
    // geometry_check.rs).
    fn check_geometry(
        &self,
        shape: &Self::Shape,
        spec: &mitcad_model::kernel::GeometryCheckSpec,
    ) -> Result<mitcad_model::kernel::GeometryCheckReport, KernelError> {
        use mitcad_model::kernel::{
            FreeEdgeName, GeometryCheckReport, GeometryFinding, OpeningName,
        };
        // Given up on a cancel (mitcad#7139, abandon.rs).
        occt(shape)?;
        let (shape, spec) = (shape.clone(), *spec);
        abandon::abandonable_on_cancel(move || {
            let params = geometry_check::ffi::GeometryCheckParams {
                gap: spec.gap,
                small: spec.small,
                intersections: spec.intersections,
            };
            let found =
                geometry_check::ffi::check_geometry(occt(&shape)?, &params).map_err(failed)?;
            Ok(GeometryCheckReport {
                solid: found.solid,
                valid: found.valid,
                intersections_failed: found.intersections_failed,
                faces: found.faces as usize,
                edges: found.edges as usize,
                vertices: found.vertices as usize,
                counts: found
                    .kinds
                    .into_iter()
                    .zip(found.counts)
                    .map(|(kind, count)| (kind, count as usize))
                    .collect(),
                findings: found
                    .findings
                    .into_iter()
                    .map(|f| GeometryFinding {
                        kind: f.kind,
                        severity: f.severity,
                        part: f.part,
                        faces: f.faces,
                        edges: f.edges,
                        vertices: f.vertices,
                        opening: usize::try_from(f.opening).ok(),
                        free_edges: f
                            .free_edges
                            .into_iter()
                            .map(|e| FreeEdgeName {
                                opening: e.opening as usize,
                                at: e.at,
                            })
                            .collect(),
                        unnamed: f.unnamed as usize,
                        value: f.value,
                        largest: f.largest,
                        closed: f.closed,
                        at: f.at,
                        from: f.from,
                        to: f.to,
                        min: [f.bounds[0], f.bounds[1], f.bounds[2]],
                        max: [f.bounds[3], f.bounds[4], f.bounds[5]],
                        detail: f.detail,
                    })
                    .collect(),
                openings: found
                    .openings
                    .into_iter()
                    .map(|o| OpeningName {
                        faces: o.faces,
                        index: o.index as usize,
                    })
                    .collect(),
            })
        })
    }

    // Check Geometry: gaps between bodies (mitcad#3307; geometry_check.rs).
    fn check_gaps_between(
        &self,
        bodies: &[(&Self::Shape, &Transform)],
        spec: &mitcad_model::kernel::GeometryCheckSpec,
    ) -> Result<mitcad_model::kernel::BodyGapsReport, KernelError> {
        use mitcad_model::kernel::{BodyGap, BodyGapsReport, FreeEdgeName, GapSide, OpeningName};
        // To the call's thread as shapes: a list of the bridge does not go
        // between threads.
        let mut shapes: Vec<Self::Shape> = Vec::with_capacity(bodies.len());
        for (shape, _) in bodies {
            occt(shape)?;
            shapes.push((*shape).clone());
        }
        let places: Vec<geometry_check::ffi::GapPlacement> = bodies
            .iter()
            .map(|(_, map)| geometry_check::ffi::GapPlacement {
                linear: std::array::from_fn(|i| map.linear[i / 3][i % 3]),
                translation: map.translation,
            })
            .collect();
        let spec = *spec;
        // Given up on a cancel (mitcad#7139, abandon.rs).
        abandon::abandonable_on_cancel(move || {
            let refs: Vec<&SharedPtr<Shape>> = shapes.iter().collect();
            let list = shape_list(&refs)?;
            let params = geometry_check::ffi::GeometryCheckParams {
                gap: spec.gap,
                small: spec.small,
                intersections: spec.intersections,
            };
            let found =
                geometry_check::ffi::check_gaps_between(&list, &places, &params).map_err(failed)?;
            let side = |s: geometry_check::ffi::GapSideInfo| GapSide {
                body: s.body as usize,
                edges: s.edges,
                free_edges: s
                    .free_edges
                    .into_iter()
                    .map(|e| FreeEdgeName {
                        opening: e.opening as usize,
                        at: e.at,
                    })
                    .collect(),
                unnamed: s.unnamed as usize,
            };
            Ok(BodyGapsReport {
                found: found.found as usize,
                gaps: found
                    .gaps
                    .into_iter()
                    .map(|g| BodyGap {
                        sides: [side(g.first), side(g.second)],
                        value: g.value,
                        largest: g.largest,
                        from: g.from,
                        to: g.to,
                        from_in_first: g.from_in_first,
                        to_in_first: g.to_in_first,
                        min: [g.bounds[0], g.bounds[1], g.bounds[2]],
                        max: [g.bounds[3], g.bounds[4], g.bounds[5]],
                    })
                    .collect(),
                openings: found
                    .openings
                    .into_iter()
                    .map(|body| {
                        body.openings
                            .into_iter()
                            .map(|o| OpeningName {
                                faces: o.faces,
                                index: o.index as usize,
                            })
                            .collect()
                    })
                    .collect(),
            })
        })
    }

    // Separate pieces of a body: Split Body's Separate Pieces
    // (mitcad#3208; connected_pieces.rs).
    fn connected_pieces(&self, shape: &Self::Shape) -> Result<Vec<Self::Shape>, KernelError> {
        let list = connected_pieces::ffi::connected_pieces(occt(shape)?).map_err(failed)?;
        Ok(shapes(&list))
    }

    // Profile offsets of a solid Extrude or Revolve (mitcad#3211;
    // profile_offset.rs).
    fn offset_regions(
        &self,
        frame: &SketchFrame,
        regions: &[ProfileRegion],
        distance: f64,
    ) -> Result<Vec<ProfileRegion>, KernelError> {
        profile_offset::offset_regions(frame, regions, distance)
    }

    // Reference collections: copies of edges as free curves (mitcad#3360;
    // edge_copies.rs).
    fn edge_copies(
        &self,
        shape: &Self::Shape,
        edges: &[EdgeName],
        curves: &[FaceName],
    ) -> Result<Self::Shape, KernelError> {
        edge_copies::ffi::edge_copies(occt(shape)?, &names(edges), &face_names(curves))
            .map_err(failed)
    }

    fn free_curve_count(&self, shape: &Self::Shape) -> Result<usize, KernelError> {
        Ok(edge_copies::ffi::free_curve_count(occt(shape)?))
    }

    fn free_curve_names(&self, shape: &Self::Shape) -> Result<Vec<Option<FaceName>>, KernelError> {
        edge_copies::ffi::free_curve_names(occt(shape)?)
            .into_iter()
            .map(|name| {
                if name.is_empty() {
                    return Ok(None);
                }
                name.parse::<FaceName>().map(Some).map_err(|_| {
                    KernelError::failed(format!("a free curve's own name is not a name: {name}"))
                })
            })
            .collect()
    }

    fn with_free_curve_names(
        &self,
        shape: &Self::Shape,
        curves: &[Option<FaceName>],
    ) -> Result<Self::Shape, KernelError> {
        let curves: Vec<String> = curves
            .iter()
            .map(|c| c.as_ref().map(ToString::to_string).unwrap_or_default())
            .collect();
        edge_copies::ffi::with_free_curve_names(occt(shape)?, &curves).map_err(failed)
    }

    // Curves on faces (mitcad#3532; intersection_curve.rs's bridge,
    // `geometry::curve_on_face`).

    fn curve_on_face(
        &self,
        shape: &Self::Shape,
        face: &FaceName,
        points: &[[f64; 3]],
    ) -> Result<mitcad_model::Curve3, KernelError> {
        let flat: Vec<f64> = points.iter().flatten().copied().collect();
        let curve = intersection_curve::ffi::curve_on_face(occt(shape)?, &face.to_string(), &flat)
            .map_err(failed)?;
        Ok(intersection_curve::curve(&curve))
    }

    fn offset_curve_on_face(
        &self,
        shape: &Self::Shape,
        face: &FaceName,
        source: &[mitcad_model::PathCurve],
        distance: f64,
    ) -> Result<Vec<mitcad_model::Curve3>, KernelError> {
        let source: Vec<sweeps::ffi::SweepCurve> = source.iter().map(sweeps::curve).collect();
        let curves = intersection_curve::ffi::offset_curve_on_face(
            occt(shape)?,
            &face.to_string(),
            &source,
            distance,
        )
        .map_err(failed)?;
        Ok(curves.iter().map(intersection_curve::curve).collect())
    }

    // Curves on faces with held ends (mitcad#4145; intersection_curve.rs's
    // bridge, `geometry::curve_on_face` with its ends).

    fn curve_on_face_with_ends(
        &self,
        shape: &Self::Shape,
        face: &FaceName,
        points: &[[f64; 3]],
        ends: &[mitcad_model::kernel::FaceCurveEnd; 2],
    ) -> Result<mitcad_model::Curve3, KernelError> {
        let flat: Vec<f64> = points.iter().flatten().copied().collect();
        let held: Vec<f64> = ends.iter().flat_map(intersection_curve::held_end).collect();
        let curve = intersection_curve::ffi::curve_on_face_with_ends(
            occt(shape)?,
            &face.to_string(),
            &flat,
            &held,
        )
        .map_err(failed)?;
        Ok(intersection_curve::curve(&curve))
    }

    // Free curves of given geometry: a sketch written to IGES (mitcad#3540;
    // free_curves.rs).
    fn free_curves(&self, curves: &[mitcad_model::Curve3]) -> Result<Self::Shape, KernelError> {
        free_curves::free_curves(curves)
    }

    // Extend up to an object (mitcad#3666; surface_offsets.rs).
    fn extend_surface_to(
        &self,
        body: &Self::Shape,
        edges: &[EdgeName],
        openings: &[mitcad_model::OpeningEdges<'_>],
        target: &mitcad_model::surface_modelling::ExtendTarget<'_, Self::Shape>,
        mode: mitcad_model::ExtendMode,
    ) -> Result<Self::Shape, KernelError> {
        use mitcad_model::surface_modelling::ExtendTarget;
        let body = occt(body)?;
        let edges = names(edges);
        let openings = surface_offsets::openings(openings);
        let mode = surface_offsets::extend_mode(mode);
        match target {
            ExtendTarget::Curves(curves) => {
                let curves: Vec<sweeps::ffi::SweepCurve> =
                    curves.iter().map(sweeps::curve).collect();
                surface_offsets::ffi::extend_surface_to_curves(
                    body, &edges, &openings, &curves, mode,
                )
            }
            ExtendTarget::Faces { shape, faces } => {
                let faces: Vec<String> = faces.iter().map(ToString::to_string).collect();
                surface_offsets::ffi::extend_surface_to_faces(
                    body,
                    &edges,
                    &openings,
                    occt(shape)?,
                    &faces,
                    mode,
                )
            }
            ExtendTarget::Plane { origin, normal } => {
                surface_offsets::ffi::extend_surface_to_plane(
                    body, &edges, &openings, *origin, *normal, mode,
                )
            }
        }
        .map_err(failed)
    }

    // The order of a split face's pieces: patterns built once (mitcad#3751;
    // piece_order.rs).
    fn piece_order(&self, shape: &Self::Shape, faces: &[usize]) -> Result<Vec<usize>, KernelError> {
        let order = piece_order::ffi::face_piece_order(occt(shape)?, &item_indices(faces)?)
            .map_err(failed)?;
        Ok(order.into_iter().map(|k| k as usize).collect())
    }

    // Copies glued onto a body: patterns built once (mitcad#3815;
    // glued_join.rs).
    fn glued_join(
        &self,
        body: &Self::Shape,
        tool: &Self::Shape,
    ) -> Result<Option<Self::Shape>, KernelError> {
        occt(body)?;
        occt(tool)?;
        let (body, tool) = (body.clone(), tool.clone());
        // (Given up on a cancel as every boolean, mitcad#6181.)
        let joined = abandon::abandonable_boolean(move || {
            glued_join::ffi::glued_join(occt(&body)?, occt(&tool)?).map_err(failed)
        })?;
        Ok((!joined.is_null()).then_some(joined))
    }

    // Symmetry Check: faces by their mirror images in a plane (mitcad#3867;
    // symmetry_check.rs).
    fn symmetry_faces(
        &self,
        shape: &Self::Shape,
        origin: [f64; 3],
        normal: [f64; 3],
        tolerance: f64,
    ) -> Result<Vec<mitcad_model::kernel::FaceSymmetry>, KernelError> {
        use mitcad_model::kernel::{FaceSymmetry, SymmetryClass};
        let found = symmetry_check::ffi::symmetry_faces(occt(shape)?, origin, normal, tolerance)
            .map_err(failed)?;
        Ok(found
            .into_iter()
            .map(|f| FaceSymmetry {
                face: f.face,
                class: match f.symmetry {
                    0 => SymmetryClass::Symmetric,
                    1 => SymmetryClass::Asymmetric,
                    _ => SymmetryClass::Unique,
                },
            })
            .collect())
    }

    fn symmetric_plane(
        &self,
        shape: &Self::Shape,
        origin: [f64; 3],
        normals: &[[f64; 3]],
        tolerance: f64,
    ) -> Result<mitcad_model::kernel::SymmetricPlane, KernelError> {
        let found = symmetry_check::ffi::symmetric_plane(
            occt(shape)?,
            origin,
            normals.as_flattened(),
            tolerance,
        )
        .map_err(failed)?;
        Ok(mitcad_model::kernel::SymmetricPlane {
            plane: usize::try_from(found.plane).ok(),
            tested: found.tested,
            ran_out: found.ran_out,
        })
    }

    fn face_centroid(&self, shape: &Self::Shape, face: &FaceName) -> Result<[f64; 3], KernelError> {
        let xyz =
            symmetry_check::ffi::faces_centroid(occt(shape)?, &face.to_string()).map_err(failed)?;
        match xyz.as_slice() {
            [x, y, z] => Ok([*x, *y, *z]),
            _ => Err(KernelError::failed(
                "the face's centroid could not be measured",
            )),
        }
    }

    // Vertex chamfers: corners of a solid cut off (mitcad#3943;
    // vertex_chamfer.rs).
    fn vertex_chamfer(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        corners: &[mitcad_model::kernel::VertexChamfer<'_>],
    ) -> Result<Self::Shape, KernelError> {
        use mitcad_model::kernel::VertexChamferDistances;
        let corners: Vec<vertex_chamfer::ffi::VertexChamferCorner> = corners
            .iter()
            .map(|corner| {
                let (distance, edges) = match corner.distances {
                    VertexChamferDistances::Equal(distance) => (distance, Vec::new()),
                    VertexChamferDistances::Edges(edges) => (
                        0.0,
                        edges
                            .iter()
                            .map(|(edge, distance)| vertex_chamfer::ffi::VertexChamferEdge {
                                edge: edge.to_string(),
                                distance: *distance,
                            })
                            .collect(),
                    ),
                };
                vertex_chamfer::ffi::VertexChamferCorner {
                    vertex: corner.vertex.to_string(),
                    distance,
                    edges,
                }
            })
            .collect();
        vertex_chamfer::ffi::vertex_chamfer(&feature.to_string(), occt(body)?, &corners)
            .map_err(failed)
    }

    // Setback distances per corner of fillets and chamfers (mitcad#3952;
    // dressup.rs).
    fn fillet_with_setbacks(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        sets: &[FilletSet<'_>],
        rolling_ball_corners: bool,
        setbacks: &[mitcad_model::kernel::CornerSetback],
    ) -> Result<Self::Shape, KernelError> {
        fillet_built(
            feature,
            body,
            sets,
            rolling_ball_corners,
            setbacks,
            FilletRide::MiddleLine,
        )
    }

    fn chamfer_with_setbacks(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        sets: &[Chamfer<'_>],
        corner: mitcad_model::features::ChamferCorner,
        setbacks: &[mitcad_model::kernel::CornerSetback],
    ) -> Result<Self::Shape, KernelError> {
        let sets = chamfer_sets(sets);
        let corner = chamfer_corner(corner);
        let setbacks = corner_setbacks(setbacks);
        // As a fillet's (mitcad#1917).
        occt(body)?;
        let body = body.clone();
        let feature = feature.to_string();
        abandon::abandonable(move || {
            dressup::ffi::chamfer(&feature, occt(&body)?, &sets, corner, &setbacks).map_err(failed)
        })
    }

    fn fillet_setback_corners(
        &self,
        body: &Self::Shape,
        sets: &[FilletSet<'_>],
        rolling_ball_corners: bool,
    ) -> Result<Vec<mitcad_model::kernel::CornerSetback>, KernelError> {
        let found = dressup::ffi::fillet_setback_corners(
            occt(body)?,
            &fillet_sets(sets),
            rolling_ball_corners,
        )
        .map_err(failed)?;
        Ok(setbacks_from(found))
    }

    fn chamfer_setback_corners(
        &self,
        body: &Self::Shape,
        sets: &[Chamfer<'_>],
        corner: mitcad_model::features::ChamferCorner,
    ) -> Result<Vec<mitcad_model::kernel::CornerSetback>, KernelError> {
        let found = dressup::ffi::chamfer_setback_corners(
            occt(body)?,
            &chamfer_sets(sets),
            chamfer_corner(corner),
        )
        .map_err(failed)?;
        Ok(setbacks_from(found))
    }

    // Faces laid flat at their own size (mitcad#4131).
    fn face_development(
        &self,
        shape: &Self::Shape,
        face: &FaceName,
    ) -> Result<mitcad_model::sheet::SheetFaceDevelopment, KernelError> {
        sheet::own_face_development(shape, face)
    }

    // Sketches on general cones and cylinders (mitcad#4290;
    // face_rulings.rs).
    fn face_rulings(
        &self,
        shape: &Self::Shape,
        face: &FaceName,
    ) -> Result<mitcad_model::kernel::FaceRulings, KernelError> {
        face_rulings::face_rulings(shape, face)
    }

    fn face_emboss(
        &self,
        spec: &mitcad_model::kernel::FaceEmbossSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        face_rulings::face_emboss(spec)
    }

    fn ruled_bands(
        &self,
        feature: FeatureUid,
        bands: &[mitcad_model::kernel::RuledBand],
    ) -> Result<Self::Shape, KernelError> {
        face_rulings::ruled_bands(feature, bands)
    }

    // Replace face carrying its tangent chain (mitcad#4429;
    // replace_carried.rs).
    fn replace_faces_carrying_tangent(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        faces: &[FaceName],
        target: &ToolInput<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        let target = Tool::new(target)?;
        replace_carried::ffi::replace_faces_carrying_tangent(
            &feature.to_string(),
            occt(body)?,
            &face_names(faces),
            &target.spec,
            &target.shapes,
        )
        .map_err(failed)
    }

    // Offset face carrying its tangent chain (mitcad#4531;
    // offset_carried.rs).
    fn offset_faces_carrying_tangent(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        faces: &[FaceName],
        distance: f64,
    ) -> Result<Self::Shape, KernelError> {
        // As offset_faces': abandonable (mitcad#1922).
        occt(body)?;
        let body = body.clone();
        let feature = feature.to_string();
        let faces = face_names(faces);
        abandon::abandonable(move || {
            offset_carried::ffi::offset_faces_carrying_tangent(
                &feature,
                occt(&body)?,
                &faces,
                distance,
            )
            .map_err(failed)
        })
    }

    // Curves across several faces (mitcad#4640; intersection_curve.rs's
    // bridge, `geometry::curve_on_faces`).
    fn curve_on_faces(
        &self,
        shape: &Self::Shape,
        faces: &[FaceName],
        points: &[[f64; 3]],
        ends: &[mitcad_model::kernel::FaceCurveEnd; 2],
    ) -> Result<mitcad_model::Curve3, KernelError> {
        let flat: Vec<f64> = points.iter().flatten().copied().collect();
        let held: Vec<f64> = ends.iter().flat_map(intersection_curve::held_end).collect();
        let curve =
            intersection_curve::ffi::curve_on_faces(occt(shape)?, &face_names(faces), &flat, &held)
                .map_err(failed)?;
        Ok(intersection_curve::curve(&curve))
    }

    // Knurls (mitcad#4614; knurl.rs).
    fn knurl(
        &self,
        body: &Self::Shape,
        spec: &mitcad_model::kernel::KnurlSpec<'_>,
    ) -> Result<mitcad_model::kernel::Knurled<Self::Shape>, KernelError> {
        knurl::knurl(body, spec)
    }

    // Sketch curves the kernel cannot build (mitcad#4817): the curve built
    // alone as free_curves.rs builds a free edge.
    fn curve_refusal(&self, curve: &mitcad_model::Curve3) -> Result<Option<String>, KernelError> {
        match free_curves::free_curves(std::slice::from_ref(curve)) {
            Ok(_) => Ok(None),
            Err(KernelError::Failed(reason)) => Ok(Some(reason)),
            Err(other) => Err(other),
        }
    }

    // Faces narrower than a tolerance (mitcad#4822; sliver_faces.rs).
    fn clean_sliver_faces(
        &self,
        body: &Self::Shape,
        tolerance: f64,
    ) -> Result<Option<mitcad_model::kernel::SliverCleaned<Self::Shape>>, KernelError> {
        sliver_faces::clean_sliver_faces(body, tolerance)
    }

    // The widest edge a change added (mitcad#4837; analysis.rs).

    fn changed_volume_and_widest_edge(
        &self,
        before: &[&Self::Shape],
        after: &[&Self::Shape],
    ) -> Result<(f64, f64, f64), KernelError> {
        let values =
            analysis::ffi::analysis_changed_volume(&*shape_list(before)?, &*shape_list(after)?)
                .map_err(failed)?;
        Ok((values[0], values[1], values[2]))
    }

    // Sketch section reads that go on past a cancel (mitcad#4163;
    // abandon.rs): the section of a detached copy, on a thread of its own.

    fn continued_section_curves(
        &self,
        shape: &Self::Shape,
        plane: &DatumPlane,
        key: mitcad_model::abandon::ContinuedKey,
    ) -> Result<Vec<mitcad_model::SectionCurve>, KernelError> {
        occt(shape)?;
        abandon::continued_section(key, || {
            // Copied here, on the thread that owns the body: the section's
            // thread reads no sub-shape the view or a model job meshes.
            let detached = self
                .detach_all(&[(shape, *plane)])
                .pop()
                .unwrap_or(Ok(None))?;
            let plane = *plane;
            let call: mitcad_model::abandon::ContinuedCall<Vec<mitcad_model::SectionCurve>> =
                match detached {
                    // The plane passes the body: no section.
                    None => Box::new(|| Ok(Vec::new())),
                    Some(copy) => Box::new(move || OcctKernel.section_curves(&copy, None, &plane)),
                };
            Ok(call)
        })
    }

    fn continued_triangle_mesh_faces(
        &self,
        shape: &Self::Shape,
        tolerance: &mitcad_model::exchange::MeshTolerance,
        key: mitcad_model::abandon::ContinuedKey,
    ) -> Result<mitcad_model::exchange::FacedTriangleMesh, KernelError> {
        occt(shape)?;
        abandon::continued_triangles(key, || {
            // Copied here, on the thread that owns the body, as a section's:
            // the copy's faces are in the body's order.
            let copy = self
                .independent_copies(&[shape])?
                .pop()
                .ok_or_else(|| KernelError::failed("the body was not copied"))?;
            let tolerance = *tolerance;
            let call: mitcad_model::abandon::ContinuedCall<
                mitcad_model::exchange::FacedTriangleMesh,
            > = Box::new(move || OcctKernel.triangle_mesh_faces(&copy, &tolerance));
            Ok(call)
        })
    }

    // Wrap Body (mitcad#5024; wrap_body.rs).
    fn wrap_body(
        &self,
        body: &Self::Shape,
        spec: &mitcad_model::kernel::WrapBodySpec,
    ) -> Result<Self::Shape, KernelError> {
        wrap_body::wrap_body(body, spec)
    }

    fn wrap_extent(
        &self,
        body: &Self::Shape,
        spec: &mitcad_model::kernel::WrapBodySpec,
    ) -> Result<Option<BoundingBox>, KernelError> {
        wrap_body::wrap_extent(body, spec)
    }

    // Split Face along a curve feature's curve on the faces (mitcad#5358;
    // surface_edits.rs).
    fn split_faces_along_curves(
        &self,
        _feature: FeatureUid,
        body: &Self::Shape,
        faces: &[FaceName],
        chains: &[Vec<mitcad_model::PathCurve>],
        extend: bool,
    ) -> Result<Self::Shape, KernelError> {
        let (curves, counts) = surface_sweeps::chains(chains);
        surface_edits::ffi::split_faces_along_curves(
            occt(body)?,
            &face_names(faces),
            &curves,
            &counts,
            extend,
        )
        .map_err(failed)
    }

    // Face sets: the edges of a set of a body's faces (mitcad#5629;
    // face_set.rs).
    fn face_set_edges(
        &self,
        shape: &Self::Shape,
        faces: &[FaceName],
    ) -> Result<mitcad_model::kernel::FaceSetEdges, KernelError> {
        let found =
            face_set::ffi::face_set_edges(occt(shape)?, &face_names(faces)).map_err(failed)?;
        face_set::face_set_edges(found)
    }

    // Face names alone (mitcad#5754; query.rs): nothing measured.
    fn face_name_lists(&self, shape: &Self::Shape) -> Result<Vec<Vec<String>>, KernelError> {
        let faces = query::ffi::face_name_lists(occt(shape)?).map_err(failed)?;
        Ok(faces.into_iter().map(|f| f.names).collect())
    }

    // Chamfers that keep the strips they leave (mitcad#5849; dressup.rs),
    // run as `chamfer_with_setbacks` is.
    fn chamfer_keeping_strips(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        sets: &[Chamfer<'_>],
        corner: mitcad_model::features::ChamferCorner,
        setbacks: &[mitcad_model::kernel::CornerSetback],
        kept_strip: f64,
    ) -> Result<Self::Shape, KernelError> {
        let sets = chamfer_sets(sets);
        let corner = chamfer_corner(corner);
        let setbacks = corner_setbacks(setbacks);
        occt(body)?;
        let body = body.clone();
        let feature = feature.to_string();
        abandon::abandonable(move || {
            dressup::ffi::chamfer_keeping_strips(
                &feature,
                occt(&body)?,
                &sets,
                corner,
                &setbacks,
                kept_strip,
            )
            .map_err(failed)
        })
    }

    // Two roundings wider than a narrow face (mitcad#5622; dressup.rs):
    // the older section, port patch 5622's RideOnContactLines.
    fn fillet_on_contact_lines(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        sets: &[FilletSet<'_>],
        rolling_ball_corners: bool,
        setbacks: &[mitcad_model::kernel::CornerSetback],
    ) -> Result<Self::Shape, KernelError> {
        fillet_built(
            feature,
            body,
            sets,
            rolling_ball_corners,
            setbacks,
            FilletRide::ContactLine,
        )
    }

    // An importer's fillet (mitcad#5974; dressup.rs): the contact-line
    // ride, a result whose edges end off their vertices kept with an info.
    fn fillet_as_imported(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        sets: &[FilletSet<'_>],
        rolling_ball_corners: bool,
        setbacks: &[mitcad_model::kernel::CornerSetback],
    ) -> Result<Self::Shape, KernelError> {
        fillet_built(
            feature,
            body,
            sets,
            rolling_ball_corners,
            setbacks,
            FilletRide::Imported,
        )
    }

    // Flat layers united in their plane (mitcad#5994; flat_union.rs).
    fn unite_flat_layer(
        &self,
        shapes: &[&Self::Shape],
        [z0, z1]: [f64; 2],
    ) -> Result<Self::Shape, KernelError> {
        let list = shape_list(shapes)?;
        flat_union::ffi::unite_flat_layer(&list, z0, z1).map_err(failed)
    }

    // Whether bodies touch within a distance (mitcad#6061; contact.rs).
    fn touch_within(
        &self,
        a: &Self::Shape,
        b: &Self::Shape,
        distance: f64,
    ) -> Result<bool, KernelError> {
        contact::ffi::touch_within(occt(a)?, occt(b)?, distance).map_err(failed)
    }

    // A loft's connection lines (mitcad#4669; sweeps.rs).
    fn loft_connections(
        &self,
        tool: &Self::Shape,
        spec: &mitcad_model::LoftSpec<'_, Self::Shape>,
    ) -> Result<Vec<Vec<[f64; 3]>>, KernelError> {
        sweeps::loft_connections(tool, spec)
    }

    // A copied design's results under its copy's names (mitcad#6081).

    fn copied_shape(
        &self,
        shape: &Self::Shape,
        _features: &std::collections::BTreeMap<FeatureUid, FeatureUid>,
        renamed: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Self::Shape, KernelError> {
        let shape = occt(shape)?;
        let from = build::ffi::carried_names(shape).map_err(failed)?;
        let to = from
            .iter()
            .map(|name| renamed(name))
            .collect::<Option<Vec<String>>>()
            .ok_or_else(|| KernelError::failed("a name of the body has no copy"))?;
        build::ffi::with_carried_names(shape, &from, &to).map_err(failed)
    }

    // Surface types of faces: Surface Type Analysis (mitcad#5960;
    // surface_types.rs).
    fn face_surface_types(
        &self,
        shape: &Self::Shape,
    ) -> Result<Vec<mitcad_model::kernel::FaceSurfaceType>, KernelError> {
        let found = surface_types::ffi::face_surface_types(occt(shape)?).map_err(failed)?;
        Ok(surface_types::face_surface_types(found))
    }

    // Flatten: faces laid flat as one net (mitcad#6260; flatten.rs).

    fn flatten_faces(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        spec: &mitcad_model::kernel::FlattenSpec<'_>,
    ) -> Result<mitcad_model::kernel::Flattened<Self::Shape>, KernelError> {
        flatten::flatten_faces(feature, body, spec)
    }

    // Rebuild Surface: faces with fewer control points (mitcad#6976;
    // rebuild_surface.rs).

    fn rebuild_surface(
        &self,
        body: &Self::Shape,
        faces: &[FaceName],
        spec: &mitcad_model::kernel::RebuildSpec,
    ) -> Result<mitcad_model::kernel::RebuiltSurface<Self::Shape>, KernelError> {
        rebuild_surface::rebuild_surface(body, faces, spec)
    }

    // An open edge measured (mitcad#6374; edge_copies.rs).
    fn free_edge_copy(
        &self,
        shape: &Self::Shape,
        opening: &mitcad_model::OpeningEdges<'_>,
        curve: &FaceName,
    ) -> Result<Self::Shape, KernelError> {
        let at: Vec<f64> = opening.at.iter().flatten().copied().collect();
        let index = i32::try_from(opening.index)
            .map_err(|_| KernelError::failed(format!("no opening {}", opening.index)))?;
        edge_copies::ffi::free_edge_copy(
            occt(shape)?,
            index,
            &face_names(opening.faces),
            &at,
            &curve.to_string(),
        )
        .map_err(failed)
    }

    // Where a body's copies lie (mitcad#6249).

    fn second_moments(&self, shape: &Self::Shape) -> Result<[f64; 6], KernelError> {
        let moments = query::ffi::second_moments(occt(shape)?).map_err(failed)?;
        Ok(moments.values)
    }

    // Solids given face by face (mitcad#6787; exact_body.rs).

    fn exact_body(
        &self,
        spec: &mitcad_model::exact_body::ExactBodySpec,
    ) -> Result<Self::Shape, KernelError> {
        exact_body::body(spec)
    }

    // Curves taken to their nearest points on faces (mitcad#6977;
    // intersection_curve.rs's bridge, `geometry::nearest_curves`).

    fn nearest_curves(
        &self,
        source: &[mitcad_model::PathCurve],
        onto: &[mitcad_model::kernel::SectionPart<'_, Self::Shape>],
    ) -> Result<Vec<mitcad_model::Curve3>, KernelError> {
        let source: Vec<sweeps::ffi::SweepCurve> = source.iter().map(sweeps::curve).collect();
        let mut shapes = shape::ffi::new_shape_list();
        let mut faces: Vec<String> = Vec::new();
        let mut counts: Vec<usize> = Vec::with_capacity(onto.len());
        for part in onto {
            occt(part.shape)?;
            shapes.pin_mut().push(part.shape.clone());
            faces.extend(part.faces.iter().map(ToString::to_string));
            counts.push(part.faces.len());
        }
        let curves = intersection_curve::ffi::nearest_curves(&source, &shapes, &faces, &counts)
            .map_err(failed)?;
        Ok(curves.iter().map(intersection_curve::curve).collect())
    }

    // Silhouettes and isoclines of faces as model curves (mitcad#7003;
    // face_outline.rs).

    fn isoclines(
        &self,
        shape: &Self::Shape,
        faces: &[FaceName],
        direction: [f64; 3],
        angle: f64,
    ) -> Result<Vec<mitcad_model::Curve3>, KernelError> {
        let curves =
            face_outline::ffi::isoclines(occt(shape)?, &face_names(faces), direction, angle)
                .map_err(failed)?;
        Ok(curves.iter().map(face_outline::curve).collect())
    }

    // Stopping between operations (mitcad#7196; cancel.rs).

    fn stop_requested(&self) -> bool {
        cancel::current().is_some_and(|(monitor, _)| monitor.is_cancelled())
    }

    // Projected edges as the lines and circles they run on (mitcad#7442;
    // sketch_ref.rs).

    fn recognised_curves(
        &self,
        curves: &[mitcad_model::Curve3],
    ) -> Result<Vec<mitcad_model::Curve3>, KernelError> {
        let mut out = curves.to_vec();
        // Only those that may be another curve than they are given as.
        let (at, stored): (Vec<usize>, Vec<sketch_ref::ffi::ModelCurve>) = curves
            .iter()
            .enumerate()
            .filter(|(_, c)| sketch_ref::may_be_recognised(c))
            .filter_map(|(i, c)| Some((i, sketch_ref::stored(c)?)))
            .unzip();
        if stored.is_empty() {
            return Ok(out);
        }
        let read = sketch_ref::ffi::recognised_curves(&stored).map_err(failed)?;
        for (i, curve) in at.into_iter().zip(&read) {
            out[i] = sketch_ref::curve(curve);
        }
        Ok(out)
    }

    // A body to cut with whose surfaces nothing else shares (mitcad#7449;
    // boolean.rs).

    fn own_surfaces(&self, shape: &Self::Shape) -> Result<Self::Shape, KernelError> {
        boolean::ffi::own_surfaces(occt(shape)?).map_err(failed)
    }

    // Faces offset alone with the roundings beside them kept (mitcad#7919;
    // offset_carried.rs).
    fn offset_faces_keeping_rounds(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        faces: &[FaceName],
        distance: f64,
    ) -> Result<Self::Shape, KernelError> {
        // As offset_faces': abandonable (mitcad#1922).
        occt(body)?;
        let body = body.clone();
        let feature = feature.to_string();
        let faces = face_names(faces);
        abandon::abandonable(move || {
            offset_carried::ffi::offset_faces_keeping_rounds(
                &feature,
                occt(&body)?,
                &faces,
                distance,
            )
            .map_err(failed)
        })
    }

    // Edges a fillet rounds as one (mitcad#7909; tangent_chain.rs).

    fn one_fillet_contour(
        &self,
        shape: &Self::Shape,
        edges: &[EdgeName],
    ) -> Result<bool, KernelError> {
        tangent_chain::ffi::one_fillet_contour(occt(shape)?, &names(edges)).map_err(failed)
    }

    // Walls on the exact faces (mitcad#8036; wall_rays.rs).
    fn wall_measure(
        &self,
        shape: &Self::Shape,
        outside: bool,
    ) -> Result<Box<dyn mitcad_model::kernel::WallMeasure>, KernelError> {
        wall_rays::measure(occt(shape)?, outside)
    }

    // The radius of a rounding (mitcad#8202; rounding_radius.rs).

    fn rounding(
        &self,
        body: &Self::Shape,
        face: &FaceName,
    ) -> Result<Option<mitcad_model::kernel::Rounding>, KernelError> {
        let read =
            rounding_radius::ffi::rounding_of(occt(body)?, &face.to_string()).map_err(failed)?;
        Ok(read.found.then_some(mitcad_model::kernel::Rounding {
            radius: read.radius,
            measured: read.measured,
        }))
    }

    fn set_rounding_radius(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        faces: &[FaceName],
        radius: f64,
    ) -> Result<Self::Shape, KernelError> {
        // As offset_faces': abandonable (mitcad#1922).
        occt(body)?;
        let body = body.clone();
        let feature = feature.to_string();
        let faces = face_names(faces);
        abandon::abandonable(move || {
            rounding_radius::ffi::set_rounding_radius(&feature, occt(&body)?, &faces, radius)
                .map_err(failed)
        })
    }
}

/// How [`fillet_built`] builds two roundings wider than a strip between
/// parallel faces, and what it does with a result whose edges end off
/// their vertices (mitcad#5622, mitcad#5974).
#[derive(Clone, Copy, PartialEq, Eq)]
enum FilletRide {
    /// On the strip's middle line ([`Kernel::fillet`]).
    MiddleLine,
    /// The older section ([`Kernel::fillet_on_contact_lines`]).
    ContactLine,
    /// The older section, such a result kept with an info
    /// ([`Kernel::fillet_as_imported`]).
    Imported,
}

/// The fillet through the bridge, with the setbacks asked for (none for
/// the worked-out ones) and its ride ([`FilletRide`]).
fn fillet_built(
    feature: FeatureUid,
    body: &SharedPtr<Shape>,
    sets: &[FilletSet<'_>],
    rolling_ball_corners: bool,
    setbacks: &[mitcad_model::kernel::CornerSetback],
    ride: FilletRide,
) -> Result<SharedPtr<Shape>, KernelError> {
    let contact_line_rides = ride != FilletRide::MiddleLine;
    let imported = ride == FilletRide::Imported;
    let sets = fillet_sets(sets);
    let setbacks = corner_setbacks(setbacks);
    // OCCT's fillet does not look at its progress range everywhere: a
    // call that does not return is given up (mitcad#1917).
    occt(body)?;
    let body = body.clone();
    let feature = feature.to_string();
    abandon::abandonable(move || {
        dressup::ffi::fillet(
            &feature,
            occt(&body)?,
            &sets,
            rolling_ball_corners,
            &setbacks,
            contact_line_rides,
            imported,
        )
        .map_err(failed)
    })
}

/// A fillet's edge sets for the bridge.
fn fillet_sets(sets: &[FilletSet<'_>]) -> Vec<dressup::ffi::FilletSet> {
    sets.iter()
        .map(|set| {
            let mut out = dressup::ffi::FilletSet {
                edges: names(set.edges),
                faces: face_names(set.faces),
                topology: match set.topology {
                    mitcad_model::kernel::FaceTopology::Both => dressup::ffi::FilletTopology::Both,
                    mitcad_model::kernel::FaceTopology::Rounded => {
                        dressup::ffi::FilletTopology::Rounded
                    }
                    mitcad_model::kernel::FaceTopology::Fillet => {
                        dressup::ffi::FilletTopology::Fillet
                    }
                },
                kind: dressup::ffi::FilletKind::Constant,
                value: 0.0,
                value2: 0.0,
                start_vertex: String::new(),
                mid: Vec::new(),
                natural: false,
                reference_face: String::new(),
                flip: false,
                curvature: set.curvature,
                weight: set.weight,
                two_span: set.two_span,
                tangent_chain: set.tangent_chain,
                knots: Vec::new(),
                radii: Vec::new(),
            };
            match set.size {
                FilletSize::Constant { radius } => out.value = radius,
                FilletSize::ChordLength { length } => {
                    out.kind = dressup::ffi::FilletKind::ChordLength;
                    out.value = length;
                }
                FilletSize::Variable {
                    start,
                    end,
                    start_vertex,
                    mid,
                    natural,
                } => {
                    out.kind = dressup::ffi::FilletKind::Variable;
                    out.value = start;
                    out.value2 = end;
                    out.start_vertex = start_vertex.map(ToString::to_string).unwrap_or_default();
                    out.mid = mid.iter().flat_map(|&(p, r)| [p, r]).collect();
                    out.natural = natural;
                }
                FilletSize::Asymmetric {
                    distance1,
                    distance2,
                    reference,
                    flip,
                } => {
                    out.kind = dressup::ffi::FilletKind::Asymmetric;
                    out.value = distance1;
                    out.value2 = distance2;
                    out.reference_face = reference.map(ToString::to_string).unwrap_or_default();
                    out.flip = flip;
                }
                FilletSize::Spline {
                    start_vertex,
                    knots,
                    radii,
                } => {
                    out.kind = dressup::ffi::FilletKind::Spline;
                    out.start_vertex = start_vertex.map(ToString::to_string).unwrap_or_default();
                    out.knots = knots.to_vec();
                    out.radii = radii.to_vec();
                }
                FilletSize::FullRound => out.kind = dressup::ffi::FilletKind::FullRound,
            }
            out
        })
        .collect()
}

/// A chamfer's edge sets for the bridge.
fn chamfer_sets(sets: &[Chamfer<'_>]) -> Vec<dressup::ffi::ChamferSet> {
    sets.iter()
        .map(|set| {
            let (kind, distance, value2) = match set.size {
                ChamferSize::EqualDistance { distance } => {
                    (dressup::ffi::ChamferKind::EqualDistance, distance, 0.0)
                }
                ChamferSize::TwoDistances {
                    distance1,
                    distance2,
                } => (
                    dressup::ffi::ChamferKind::TwoDistances,
                    distance1,
                    distance2,
                ),
                ChamferSize::DistanceAngle { distance, angle } => {
                    (dressup::ffi::ChamferKind::DistanceAngle, distance, angle)
                }
            };
            dressup::ffi::ChamferSet {
                edges: names(set.edges),
                faces: face_names(set.faces),
                kind,
                distance,
                value2,
                reference_face: set.reference.map(ToString::to_string).unwrap_or_default(),
                flip: set.flip,
                tangent_chain: set.tangent_chain,
            }
        })
        .collect()
}

fn chamfer_corner(
    corner: mitcad_model::features::ChamferCorner,
) -> dressup::ffi::ChamferCornerKind {
    use mitcad_model::features::ChamferCorner;
    match corner {
        ChamferCorner::Chamfer => dressup::ffi::ChamferCornerKind::Chamfer,
        ChamferCorner::Miter => dressup::ffi::ChamferCornerKind::Miter,
        ChamferCorner::Blend => dressup::ffi::ChamferCornerKind::Blend,
    }
}

/// Setbacks asked for at listed corners for the bridge (mitcad#3952).
fn corner_setbacks(
    setbacks: &[mitcad_model::kernel::CornerSetback],
) -> Vec<dressup::ffi::CornerSetback> {
    setbacks
        .iter()
        .map(|s| dressup::ffi::CornerSetback {
            vertex: s.vertex.to_string(),
            distance: s.distance,
        })
        .collect()
}

/// The bridge's corners with their setbacks, by vertex name; a name that
/// does not read as one is left out.
fn setbacks_from(
    found: Vec<dressup::ffi::CornerSetback>,
) -> Vec<mitcad_model::kernel::CornerSetback> {
    found
        .into_iter()
        .filter_map(|s| {
            Some(mitcad_model::kernel::CornerSetback {
                vertex: s.vertex.parse::<VertexName>().ok()?,
                distance: s.distance,
            })
        })
        .collect()
}

/// Face or edge indices for the bridge (mitcad#714).
fn item_indices(items: &[usize]) -> Result<Vec<u32>, KernelError> {
    items
        .iter()
        .map(|&i| u32::try_from(i).map_err(|_| KernelError::failed(format!("no item {i}"))))
        .collect()
}

fn item_box(found: query::ffi::BoundingBox) -> Option<BoundingBox> {
    (!found.empty).then_some(BoundingBox {
        min: found.min,
        max: found.max,
    })
}

/// The name of a selection's sub-shape, empty for the whole body.
fn sub_name<S>(selection: &Selection<'_, S>) -> String {
    selection.name.map(ToString::to_string).unwrap_or_default()
}

fn shape_list(
    shapes: &[&SharedPtr<Shape>],
) -> Result<cxx::UniquePtr<shape::ffi::ShapeList>, KernelError> {
    let mut list = shape::ffi::new_shape_list();
    for shape in shapes {
        occt(shape)?;
        list.pin_mut().push((*shape).clone());
    }
    Ok(list)
}

fn analysis_plane(plane: &DatumPlane) -> analysis::ffi::AnalysisPlane {
    analysis::ffi::AnalysisPlane {
        origin: plane.origin,
        normal: plane.normal(),
    }
}

fn section_of(section: &analysis::ffi::AnalysisSection) -> Section<SharedPtr<Shape>> {
    Section {
        curves: section.curves(),
        faces: section.faces(),
        edge_count: section.edge_count(),
        face_count: section.face_count(),
        length: section.length(),
        area: section.area(),
        hole_count: section.hole_count(),
    }
}

/// `clip_all` (mitcad#438): the clips on all cores; one by one when the
/// shapes cannot be listed.
fn clip_all_on_cores(
    kernel: &OcctKernel,
    items: &[(&SharedPtr<Shape>, DatumPlane)],
) -> Vec<Result<SharedPtr<Shape>, KernelError>> {
    let shapes: Vec<&SharedPtr<Shape>> = items.iter().map(|(shape, _)| *shape).collect();
    let Ok(list) = shape_list(&shapes) else {
        return items
            .iter()
            .map(|(shape, plane)| kernel.clip(shape, plane))
            .collect();
    };
    let planes: Vec<_> = items
        .iter()
        .map(|(_, plane)| analysis_plane(plane))
        .collect();
    match analysis::ffi::analysis_clip_all(&list, &planes) {
        Ok(clips) => items
            .iter()
            .enumerate()
            .map(|(i, (shape, _))| {
                let error = clips.error(i);
                if !error.is_empty() {
                    return Err(failed_with(&error));
                }
                let clipped = clips.shape(i);
                // Null: the body whole, as `clip` gives it.
                Ok(if clipped.is_null() {
                    (*shape).clone()
                } else {
                    clipped
                })
            })
            .collect(),
        Err(error) => {
            let error = failed(error);
            items.iter().map(|_| Err(error.clone())).collect()
        }
    }
}
