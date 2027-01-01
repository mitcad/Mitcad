// SPDX-License-Identifier: MIT
//! A mock geometry kernel for the model tests. Shapes record the operations
//! that built them and carry face names and face-pair edges the way the
//! OCCT facade names them, so references, recompute and the body state can
//! be tested without OCCT. Tests steer booleans and failures through the
//! kernel's settings.
//!
//! A crate of its own on `mitcad-model-base` alone (mitcad#777), so that an
//! edit here rebuilds only the test binaries. The model re-exports it as
//! `mitcad_model::testing` under its `testing` feature and uses it in its
//! own unit tests as a dev-dependency.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use mitcad_model_base::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model_base::exchange::{
    BodyKind, ExportBody, ExportFormat, ExportOptions, ImportBody, ReadOptions,
};
use mitcad_model_base::ids::FeatureUid;
use mitcad_model_base::internal::kernel::simple_extrude;
use mitcad_model_base::kernel::{
    Axis, Cylinder, ExtrudeFeatureSpec, ExtrudeSide, ExtrudeStart, HoleEnd, HoleSpec, Plane,
    RevolveSpec, SheetLean, SideEnd, Target, ThreadSpec, WallLocation,
};
use mitcad_model_base::kernel::{
    BooleanOp, BooleanOutput, BooleanPiece, BoundingBox, Chamfer, ChamferCorner, ExtrudeSpec,
    Kernel, KernelError, MassProperties,
};
use mitcad_model_base::kernel::{DraftSpec, FilletSet, FilletSize, ShellSpec, ToolInput};
use mitcad_model_base::kernel::{FacePoints, FontGlyphs, FontRequest, Glyph};
use mitcad_model_base::monitor::RecomputeMonitor;
use mitcad_model_base::sweeps::PipeCorners;
use mitcad_model_base::sweeps::{
    CoilSpec, LoftSection, LoftSpec, PipeSection, PipeSpec, RibSpec, SweepSpec,
};
use mitcad_model_base::sweeps::{LoftEndKind, PathCurve};
use mitcad_model_base::topo::{EdgeName, FaceBoundaryRef, FaceName, RoleKey, SegmentKey};
use mitcad_model_base::transform::{Instance, PrimitiveShape, PrimitiveSpec, Transform};

// Flex (mitcad#1713).
use mitcad_model_base::flex::{
    EndPort, FlexRoute, FlexRouteSpec, FlexSection, FlexSolidSpec, RouteNode, RouteSample,
};
// Flex drape (mitcad#1713).
use mitcad_model_base::flex_drape::{
    DrapeContact, DrapeNodes, DrapeNodesSpec, DrapeStep, DrapeStepSpec,
};

/// Temporary folders of a test's own (mitcad#1017).
pub mod temp;
pub use temp::{TempFolder, remove_temp, unique_temp_dir, unique_temp_path};
// The mock's profile offsets (mitcad#3211).
mod profile_offset;
// Extruded profiles measured exactly (mitcad#6562).
mod profile_prisms;
use profile_prisms::MockPrism;
// The geometry of extruded rectangles and circles (mitcad#6630).
mod prisms;
pub use prisms::{Prism, PrismGeometry};
// Rooms cut in boxes, and the pieces they leave (mitcad#7514).
mod rooms;
pub use rooms::Room;
/// The design import's tests (mitcad#6630).
pub mod replay;
// Sheets with bends (mitcad#6945).
mod bent_sheets;

#[derive(Debug, Clone, PartialEq)]
pub struct MockShape {
    /// The operations that built the shape, e.g. `cut(prism(F2:0..20),prism(F4:0..30))`.
    pub history: String,
    pub faces: Vec<FaceName>,
    /// Pairs of faces that meet in an edge.
    pub edges: Vec<(FaceName, FaceName)>,
    pub bounds: Option<BoundingBox>,
    /// The solids of a shape made of several, else empty.
    pub parts: Vec<MockShape>,
    /// The extrusions the shape is made of, with
    /// [`MockKernel::prism_geometry`], else empty.
    pub prisms: Vec<Arc<Prism>>,
}

/// The faces of a shape that is its mesh ([`Kernel::wall_measure`]): how
/// many.
struct MeshWalls(usize);

impl mitcad_model_base::kernel::WallMeasure for MeshWalls {
    fn faces(&self) -> Vec<mitcad_model_base::kernel::WallFace> {
        vec![mitcad_model_base::kernel::WallFace::Mesh; self.0]
    }

    fn walls(
        &self,
        _at: &[mitcad_model_base::kernel::WallProbe],
    ) -> Result<Vec<mitcad_model_base::kernel::WallFound>, KernelError> {
        Err(KernelError::Unsupported("walls on the exact faces"))
    }

    fn narrowest(
        &self,
        _at: &[mitcad_model_base::kernel::WallProbe],
    ) -> Result<Vec<Option<mitcad_model_base::kernel::ExactWall>>, KernelError> {
        Err(KernelError::Unsupported("walls on the exact faces"))
    }
}

impl MockShape {
    fn has_face(&self, reference: &FaceName) -> bool {
        self.faces.iter().any(|f| f.matches(reference))
    }

    fn matching_edges(&self, edge: &EdgeName) -> Vec<&(FaceName, FaceName)> {
        let [a, b] = edge.faces();
        self.edges
            .iter()
            .filter(|(x, y)| (x.matches(a) && y.matches(b)) || (x.matches(b) && y.matches(a)))
            .collect()
    }

    fn merged(history: String, shapes: &[&MockShape], lost: &[FaceName]) -> MockShape {
        let mut faces = Vec::new();
        let mut edges = Vec::new();
        let mut bounds: Option<BoundingBox> = None;
        for shape in shapes {
            faces.extend(shape.faces.iter().filter(|f| !lost.contains(f)).cloned());
            edges.extend(
                shape
                    .edges
                    .iter()
                    .filter(|(a, b)| !lost.contains(a) && !lost.contains(b))
                    .cloned(),
            );
            bounds = match (bounds, shape.bounds) {
                (Some(a), Some(b)) => Some(a.union(&b)),
                (a, b) => a.or(b),
            };
        }
        MockShape {
            history,
            faces,
            edges,
            bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        }
    }
}

/// A box primitive's bottom plane: a point on it and its normal.
pub type BoxPlane = ([f64; 3], [f64; 3]);

/// The topology indices and positions of the two vertices of a named edge.
type EdgeVertices = [(usize, [f64; 3]); 2];

#[derive(Default)]
pub struct MockKernel {
    /// Measures shapes (`mass_properties` of their bounding boxes; scaled
    /// patterns, mitcad#59); otherwise it measures nothing.
    pub measures: Cell<bool>,
    /// Operation name -> number of calls.
    pub calls: RefCell<BTreeMap<&'static str, usize>>,
    /// Operations that fail: "extrude", "join", "cut", "intersect", "fillet", "chamfer".
    pub fail: RefCell<BTreeSet<&'static str>>,
    /// A boolean fails only when one target has this exact shape history.
    pub boolean_fail_targets: RefCell<BTreeSet<String>>,
    /// A boolean fails when its tool has this exact shape history.
    pub boolean_fail_tools: RefCell<BTreeSet<String>>,
    /// An intersection finds nothing, without an error, when its tool has
    /// this exact shape history, however the two lie.
    pub intersect_empty_tools: RefCell<BTreeSet<String>>,
    /// Operations that fail with this text, as the geometry kernel's
    /// (mitcad#1612: a text with its places, `placed_error`'s tail, or an
    /// older one that names faces, edges and points).
    pub fail_text: RefCell<BTreeMap<&'static str, String>>,
    /// Operations that fail as one whose allocation failed does (mitcad#80).
    pub out_of_memory: RefCell<BTreeSet<&'static str>>,
    /// Which targets a boolean touches, by index; all when None.
    pub touch: RefCell<Option<Vec<bool>>>,
    /// Which solids of a join's target made of several the tool reaches,
    /// by index of its solids; all when None. The others come out as
    /// pieces of their own with the target as their source, before the
    /// joined piece, as the kernel gives them (mitcad#1003).
    pub join_parts: RefCell<Option<Vec<bool>>>,
    /// Pieces a cut or intersection leaves of each touched target: 1 unless
    /// set, 0 removes the target.
    pub split: Cell<Option<usize>>,
    /// Faces that booleans remove from their results.
    pub lose: RefCell<Vec<FaceName>>,
    /// Tools of faces are pockets (Cut) instead of bosses (Join).
    pub voids: Cell<bool>,
    /// Axis-plane Pocket Insert sweeps report that the part needs Back.
    pub insertion_axis_incomplete: Cell<bool>,
    /// Plane normals about which `symmetry_faces` cannot class a face and
    /// fails, as the geometry kernel's check does when it cannot bound an
    /// image closely enough (mitcad#5459); a normal counts either way
    /// round.
    pub symmetry_undecided: RefCell<Vec<[f64; 3]>>,
    /// `symmetric_plane` runs out of its limit of work about every plane
    /// (mitcad#6117).
    pub symmetry_runs_out: Cell<bool>,
    /// What `face_geometry` returns, by face name (planar ends and starts
    /// of prisms otherwise).
    pub surfaces: RefCell<BTreeMap<String, SurfaceGeometry>>,
    /// Data exchange: the bodies `read_file` returns by path, and the files
    /// `write_file` wrote (path, format, body names and colours).
    pub files: RefCell<BTreeMap<String, Vec<ImportBody<MockShape>>>>,
    #[allow(clippy::type_complexity)]
    pub written: RefCell<Vec<(String, ExportFormat, Vec<(String, Option<[f64; 3]>)>)>>,
    /// `write_file` also makes the file when set, as many bytes as this of
    /// text that does not compress to nothing (mitcad#2043: a Zip of the
    /// files written); it only records what it wrote otherwise.
    pub written_file_bytes: Cell<Option<usize>>,
    /// The placements of each body of each `write_file` (mitcad#19).
    pub written_placements: RefCell<Vec<Vec<Vec<mitcad_model_base::exchange::BodyPlacement>>>>,
    /// The assembly structure `read_file_structure` returns by path
    /// (mitcad#1274); a path not listed reads as `files` has it.
    pub assemblies:
        RefCell<BTreeMap<String, mitcad_model_base::exchange::ImportAssembly<MockShape>>>,
    /// The STEP and IGES unit of each `write_file` and the millimetres per
    /// unit of each `read_file` (P11: metric defaults).
    pub write_units: RefCell<Vec<mitcad_model_base::exchange::LengthUnit>>,
    pub read_units: RefCell<Vec<f64>>,
    /// Notes of the results of operations (P9): "fillet" -> what a smaller
    /// fillet would say; `notes` gives them for shapes the operation made.
    pub notes: RefCell<BTreeMap<&'static str, String>>,
    /// The places of those notes (mitcad#1327): "fillet" -> the faces and
    /// points its note is about; `note_places` gives them beside `notes`.
    pub note_places: RefCell<BTreeMap<&'static str, Vec<mitcad_model_base::notice::NoticePlace>>>,
    /// Infos of the results of operations (mitcad#1106), as `notes`.
    pub infos: RefCell<BTreeMap<&'static str, String>>,
    /// Profile features: what the extrude, revolve, hole and thread calls
    /// were asked for, one line each.
    pub specs: RefCell<Vec<String>>,
    /// Sketches (S1): what `curves_of` lists for any name on a shape that
    /// has faces.
    pub curves: RefCell<Vec<mitcad_model_base::kernel::Curve3>>,
    /// Paths of sweeps (F3): the curve `curves_of` gives for a name, before
    /// `curves`.
    pub named_curves: RefCell<BTreeMap<String, mitcad_model_base::kernel::Curve3>>,
    /// The mock topology of the open edges used by linked projections.
    pub named_edge_vertices: RefCell<BTreeMap<String, EdgeVertices>>,
    /// Implicit supporting-face profile boundaries, keyed by face name.
    pub face_boundaries:
        RefCell<BTreeMap<String, Vec<(EdgeName, mitcad_model_base::kernel::Curve3)>>>,
    /// Recompute cancellation (P7): the operation that cancels the monitor
    /// when it is called, as a cancel that comes during an evaluation.
    pub cancel_on: RefCell<Option<(&'static str, Arc<RecomputeMonitor>)>>,
    /// Cancellation inside an operation (P7e): the monitor of the
    /// evaluation that runs (`interruptible`). With `stop_on_cancel`, an
    /// operation called once it is cancelled fails, as a kernel operation
    /// stopped inside.
    pub interrupt: RefCell<Option<Arc<RecomputeMonitor>>>,
    pub stop_on_cancel: Cell<bool>,
    /// A file's read (`read_file`, `read_file_structure`) runs until the
    /// monitor of `interruptible` is cancelled (30 s at most) and then
    /// fails as one stopped inside: a long STEP transfer that the memory
    /// guard or the user stops (mitcad#2032). Without such a monitor the
    /// read is as usual.
    pub read_waits_for_cancel: Cell<bool>,
    /// The reads of `read_waits_for_cancel` that began their transfer under
    /// a monitor, for a test's other thread (mitcad#2977): a memory guard's
    /// readings, or a user's cancel, that must come only once the read runs.
    pub reads_begun: Arc<ReadsBegun>,
    /// A body's triangles (`triangle_mesh`) take until the monitor of
    /// `interruptible` is cancelled (30 s at most), and then fail as an
    /// operation stopped inside (mitcad#6426). Without such a monitor they
    /// are as usual.
    pub meshes_wait_for_cancel: Cell<bool>,
    /// 3MF export (mitcad#13): the tolerances `triangle_mesh` was asked for.
    pub mesh_tolerances: RefCell<Vec<mitcad_model_base::exchange::MeshTolerance>>,
    /// Joints (mitcad#55): what `edge_geometry` returns by edge name
    /// (lines otherwise), and `vertex_point` by vertex name.
    pub edge_curves: RefCell<BTreeMap<String, CurveGeometry>>,
    pub vertex_points: RefCell<BTreeMap<String, mitcad_model_base::datum::Vec3>>,
    /// What `vertex_before_merge` answers (mitcad#8151): a vertex's name now
    /// by the one it had before a join merged its faces.
    pub vertices_before_merge: RefCell<BTreeMap<String, String>>,
    /// What `edge_before_merge` and `face_before_merge` answer (W-768): the
    /// name now, which part of it the name meant, and of how many.
    pub edges_before_merge: RefCell<BTreeMap<String, (String, usize, usize)>>,
    pub faces_before_merge: RefCell<BTreeMap<String, (String, usize, usize)>>,
    /// Fillets repeated on a pattern's copies (mitcad#105): edge middles
    /// by edge name; `edge_middles` lists the shape's edges that have one
    /// (along y, 1 mm long).
    pub middles: RefCell<BTreeMap<String, [f64; 3]>>,
    /// Copies of added material that stand on nothing (`supported_copies`):
    /// their index among the copies of one call.
    pub unsupported: RefCell<BTreeSet<usize>>,
    /// Body edges and vertices in a sketch's plane (mitcad#256): the
    /// vertices `indexed_element` lists, by name and place, on any shape that
    /// has faces.
    pub vertices: RefCell<Vec<(String, [f64; 3])>>,
    /// Pieces a cut or intersection leaves of each touched target, as their
    /// bounding boxes in geometric order (mitcad#408): `#k` pieces with
    /// these bounds instead of `split`'s.
    pub piece_boxes: RefCell<Option<Vec<BoundingBox>>>,
    /// The radius of each hole wall `hole_tool` made, by face name, which
    /// `face_cylinder` gives such a wall (half the bounds' width otherwise;
    /// mitcad#436), and a pattern's copies of it (mitcad#1262). A test may
    /// give another cylindrical face its radius here: a cut circle's side
    /// is otherwise as wide as the body's bounds.
    pub hole_radii: RefCell<BTreeMap<String, f64>>,
    /// The cylinder of each round side a revolve made of a profile line
    /// along its axis, by face name, which `face_cylinder` gives such a
    /// side (mitcad#1632: the axis is the revolve's, the radius the line's
    /// distance from it, internal where the profile lies farther out).
    pub face_cylinders: RefCell<BTreeMap<String, Cylinder>>,
    /// The cylinder of a face on one shape, by the shape's history and the
    /// face's name, before `face_cylinders`: what a join left of the face, as
    /// the joined shape's bounds are not the face's (mitcad#7420).
    pub shape_cylinders: RefCell<BTreeMap<(String, String), Cylinder>>,
    /// The mesh `triangle_mesh` gives a shape, by its history, instead of
    /// its bounding box (TL6b: a round holder modelled as a part).
    pub shape_meshes: RefCell<BTreeMap<String, mitcad_model_base::exchange::TriangleMesh>>,
    /// What a modelled thread leaves of each face it threads, by the
    /// threaded shape's history and the face's name: the span (from, to)
    /// along the face's axis (from its low end) that `face_cylinder` gives
    /// it instead of the bounds' height (mitcad#628). As the OCCT facade: a
    /// crest on the face leaves it between the cones of the end chamfers, a
    /// crest off it only what lies outside the thread's part.
    pub face_spans: RefCell<BTreeMap<(String, String), (f64, f64)>>,
    /// A cut by a box primitive takes the box as the half-space beyond its
    /// bottom face and clips the target's bounds by that plane (a derived
    /// part's end cuts, mitcad#443); the box planes are kept by history.
    pub half_space_cuts: Cell<bool>,
    pub box_planes: RefCell<BTreeMap<String, BoxPlane>>,
    /// A cut keeps its target's bounds: it takes material from inside the
    /// box, as a member's plumb cuts and birdsmouth notches do (mitcad#521).
    pub cuts_keep_bounds: Cell<bool>,
    /// Faces that meet in an edge on what a cut leaves (mitcad#6892: a
    /// hole's wall and the face it opens on, whose edge `edge_curves` gives
    /// its circle): each pair the result has both faces of.
    pub cut_edges: RefCell<Vec<(FaceName, FaceName)>>,
    /// A box's faces lie on its bounds (mitcad#524): `face_plane` gives
    /// `bottom` and `top` (-z, +z) and `side0` to `side3` (-y, +x, +y, -x)
    /// there, `face_boxes` each face's slab of the bounds,
    /// `face_point_normal` the point of that slab nearest to a point
    /// (mitcad#1603), `segment_crossings` where a segment enters and
    /// leaves the bounds, and `face_meshes` and `triangle_mesh_faces` each
    /// face's triangles (mitcad#6902).
    pub box_faces: Cell<bool>,
    /// A stitch's faces close up into a solid (mitcad#456); a surface body
    /// otherwise.
    pub stitch_closes: Cell<bool>,
    /// Faces (by name) a cut splits in two (mitcad#537): one piece at the
    /// centre of the tool's bounds, the other at its mirror image through
    /// the centre of the target's, numbered `#0` and `#1` in the order of
    /// those points (x, then y, then z) as the OCCT kernel numbers pieces
    /// in a geometric order; each piece meets the faces the face met.
    pub split_faces: RefCell<BTreeSet<String>>,
    /// The pieces' points by the bounds of the cut's result and the
    /// piece's name: `face_boxes` gives a piece the box of its point (and
    /// other faces the shape's bounds) when `box_faces` is off.
    pub piece_points: RefCell<Vec<(BoundingBox, String, [f64; 3])>>,
    /// `physical_properties` of the bounding box (its volume and area, the
    /// mass by the density; the print estimate, mitcad#620); otherwise the
    /// kernel has none.
    pub physical: Cell<bool>,
    /// `interferences` of the bounding boxes (the gravity tool's tests,
    /// mitcad#1713); otherwise the kernel has none.
    pub box_interferences: Cell<bool>,
    /// With `box_interferences`: the pairs whose overlap cannot be computed
    /// (mitcad#6392), by their indices in the list `interference_check` is
    /// asked about, the smaller first.
    pub uncomputed_overlaps: RefCell<BTreeSet<(usize, usize)>>,
    /// `without_rings` excuses the whole overlap where threads that mate
    /// give a ring (mitcad#7255); otherwise the kernel cannot split one.
    pub rings_take_overlaps: Cell<bool>,
    /// A cancel that comes while bodies are measured (mitcad#7238): so many
    /// calls of `measure_between`, the forks' too, until the monitor is
    /// cancelled.
    pub cancel_after_measures: RefCell<Option<(Arc<AtomicUsize>, Arc<RecomputeMonitor>)>>,
    /// Measure (mitcad#646): `measure` names the selection's kind,
    /// `measure_between` gives the closest points of the selections' boxes
    /// (a planar face's box flattened onto its plane) and the angle of two
    /// planar faces' normals, and `datum_shape` gives a datum's box. A
    /// shape `transform_shape` made is measured on the shape it was moved
    /// from (kept in `moved`), then moved. Straight extrusions' faces on
    /// lines are planes (`face_plane`), kept in `side_planes` by face name
    /// (the last extrusion's of that name). Otherwise none of these.
    pub measures_selections: Cell<bool>,
    pub side_planes: RefCell<BTreeMap<String, Plane>>,
    #[allow(clippy::type_complexity)]
    pub moved: RefCell<Vec<(MockShape, MockShape, Transform)>>,
    /// Drawings' hole tags (mitcad#707): `round_holes` gives each shape
    /// with bounds one hole of this diameter through its box along Z, at
    /// the middle of its top; none otherwise.
    pub box_holes: Cell<Option<f64>>,
    /// The faces and edges queries' geometry (mitcad#714): areas of faces
    /// and boxes of faces or edges by name. Without one a face's area is 0
    /// and its box its slab of the bounds (a box's `bottom`, `top`, `side0`
    /// to `side3`) or the bounds; an edge's box is that of its
    /// `edge_geometry` ends.
    pub face_areas: RefCell<BTreeMap<String, f64>>,
    pub item_boxes: RefCell<BTreeMap<String, BoundingBox>>,
    /// `split_body` by a plane square to an axis cuts the bounds there:
    /// the first piece below it along the normal, the second above
    /// (mitcad#714); otherwise each piece keeps the body's bounds.
    pub split_bounds: Cell<bool>,
    /// `split_body` into two by a flat patch (a face `patch_regions` made)
    /// square to an axis cuts the bounds there as `split_bounds` does, the
    /// piece on its high side first: the patch's normal is not known, so
    /// the order says nothing of which side is which (Bend Board finds its
    /// sides by where the pieces lie).
    pub split_patch_bounds: Cell<bool>,
    /// `face_geometries` and `edge_geometries` describe every face and
    /// edge as `face_geometry` (else `face_plane`) and `edge_geometry` do
    /// (mitcad#714); otherwise the kernel has neither.
    pub lists_geometry: Cell<bool>,
    /// Drawings' sections (mitcad#717): `project_view` keeps what lies
    /// behind a section's plane of each box and gives where the plane cuts
    /// it as a cut face; every edge whole and no cut faces otherwise.
    pub cuts_sections: Cell<bool>,
    /// Drawings' sections along an offset or an angled line (mitcad#6999):
    /// with `cuts_sections`, `project_view` cuts each box leg by leg and
    /// draws an angled section's legs turned into one plane, as the kernel
    /// does; by the first leg's plane alone otherwise.
    pub cuts_along_legs: Cell<bool>,
    /// Drawings (mitcad#1033): the histories of the shapes each
    /// `project_view` call was given, in order.
    pub projected: RefCell<Vec<Vec<String>>>,
    /// Drawings (mitcad#1033): `project_view` marks its projections as
    /// made from a triangulation (`polygonal`), as the kernel's quick path
    /// does; otherwise as exact.
    pub projects_polygonal: Cell<bool>,
    /// Drawings (mitcad#1997): the scale each `project_view` call was
    /// given (`ViewSpec::scale`), in order.
    pub projected_scales: RefCell<Vec<Option<f64>>>,
    /// Drawings (mitcad#2479): the section plane each `project_view` call
    /// was given (`ViewSpec::section`, with its bound), in order.
    pub projected_sections: RefCell<Vec<Option<mitcad_model_base::drawing_view::CutPlane>>>,
    /// Drawings (mitcad#3954): the cutting line of more than one leg each
    /// `project_view` call was given (`ViewSpec::section_path`), in order.
    pub projected_paths: RefCell<Vec<Option<mitcad_model_base::drawing_view::CutPath>>>,
    /// Drawings (mitcad#3135): the shapes each `project_view` call was
    /// told to leave whole (`ViewSpec::uncut`), in order.
    pub projected_uncut: RefCell<Vec<Vec<usize>>>,
    /// Drawings (mitcad#3519): the local sections each `project_view`
    /// call was given (`ViewSpec::local`), in order.
    pub projected_locals: RefCell<Vec<Vec<mitcad_model_base::drawing_view::LocalCut>>>,
    /// Drawings (mitcad#1286): lines in the model (polylines through
    /// these points) that `project_view` draws as visible in every view
    /// besides the boxes' edges, as the kernel draws the rim of a hole the
    /// eye sees; a curve left out is one the part hides.
    pub drawn_curves: RefCell<Vec<Vec<[f64; 3]>>>,
    /// Drawings (mitcad#1361): the cut faces a section's `project_view`
    /// gives (each its closed loops of points in the model, the last not
    /// repeated) in place of where its plane cuts the boxes, when there
    /// are any: a part with a step and a hole that a box is not.
    pub drawn_cuts: RefCell<Vec<Vec<Vec<[f64; 3]>>>>,
    /// Section Analysis (mitcad#824): `section` cuts the bounds as
    /// `section_curves` does (one edge per side of the polygon, one face
    /// when there are edges, the polygon's perimeter and area); otherwise
    /// the kernel has no sections.
    pub sections: Cell<bool>,
    /// The recompute's workers (mitcad#842): what this kernel and its
    /// forks did on which threads, and extrusions that wait for one
    /// another ([`WorkerLog`]); forks share it.
    pub workers: RefCell<Option<Arc<WorkerLog>>>,
    /// Results found in the result store keep their bodies' shapes packed
    /// until something reads them (`shape_unpacker`, mitcad#858);
    /// otherwise they are read whole (`shape_from_bytes`, counted).
    pub lazy: Cell<bool>,
    /// A modelled thread's pieces (mitcad#1231): with this, a groove makes
    /// four pieces a turn (whole turns over its part), named as the OCCT
    /// facade names them from the nearer end of the face
    /// (`F3:low_thread(F2:side(c1))#0`, `F3:high_thread(…)#0`), each with
    /// its number along the thread from the pieces' count on
    /// (`F3:thread(…)#<count + k>`) as another name ([`Self::face_aliases`]),
    /// meeting the next piece, the face where the part ends inside it and
    /// an end chamfer's cone; otherwise one face `F3:thread(…)`.
    pub thread_pieces: Cell<bool>,
    /// A face's other names by its name (the OCCT facade gives a face
    /// several; [`MockShape`] one each): `faces` lists them after the name,
    /// and a face or edge name finds the face by them too. Shared with the
    /// kernel's forks, which may compute the thread.
    pub face_aliases: Arc<Mutex<BTreeMap<String, Vec<String>>>>,
    /// The material behind threaded faces (mitcad#1262): with a radius,
    /// every shape with bounds is a tube about the vertical axis through
    /// the middle of its bounds, from this bore out to half the bounds'
    /// width, and `segment_crossings` gives where a segment crosses its
    /// round walls (its ends and its faces' names left as they are; before
    /// `box_faces`).
    pub tube_bore: Cell<Option<f64>>,
    /// The work along one vertical blind hole's axis enters the surrounding
    /// solid at this floor point, rather than at the box's top.
    pub blind_hole_floor: Cell<Option<[f64; 3]>>,
    /// Outlines of faces seen along a direction (mitcad#1265): faces on a
    /// cylinder or a cone by name, whose boundary edges `curves_of` gives
    /// (the end circles and the seam) and whose outline `face_outline`
    /// works out ([`RoundFace`]); `face_outline` of another face is
    /// unsupported.
    pub round_faces: RefCell<BTreeMap<String, RoundFace>>,
    /// Operations whose results come out empty, as a broken union does
    /// (mitcad#1273): "unite", "join", "cut", "intersect". The result's
    /// history is `empty(<history>)`, without faces, edges or bounds, and
    /// `solid_count` gives it no solid (other shapes are not counted).
    pub empty_results: RefCell<BTreeSet<&'static str>>,
    /// `boundary_regions` finds no closed region while its tools are at most
    /// this many (mitcad#7998): a box that leaks, or one whose slit a sheet
    /// more closes.
    pub open_until: Cell<usize>,
    /// Boxes that stand for surface bodies, by their feature (mitcad#7493):
    /// `solid_count` gives a shape made of these alone no solid, and an
    /// intersection of such a target or with such a tool has no piece.
    pub surface_boxes: RefCell<BTreeSet<&'static str>>,
    /// Wrapped Embosses on a turned design (mitcad#1315): with this,
    /// `face_cylinder` gives an extrusion's side its axis along the
    /// extrusion's direction (kept in `extrusion_directions` by feature)
    /// through the middle of the bounds; otherwise along +Z.
    pub extrusion_axes: Cell<bool>,
    /// The direction of each feature's last extrusion. Shared with the
    /// kernel's forks, which may extrude.
    pub extrusion_directions: Arc<Mutex<BTreeMap<FeatureUid, [f64; 3]>>>,
    /// Intersection curves (mitcad#1405): the pieces `intersection_curves`
    /// gives instead of working them out (a crossing that branches);
    /// otherwise it samples the first chain as [`MockKernel::intersection_curves`]
    /// tells.
    pub crossing: RefCell<Option<Vec<mitcad_model_base::kernel::Curve3>>>,
    /// Intersections by the bounds (mitcad#1534): a target whose bounds
    /// lie within the tool's is the one piece as it was (its faces, edges
    /// and bounds; the history `common(<target>,<tool>)`), as the OCCT
    /// facade gives a target lying wholly inside the tool; one whose bounds
    /// do not overlap the tool's by volume is not touched; the others as
    /// without this.
    pub intersects_by_bounds: Cell<bool>,
    /// Points on faces of 3D sketches (mitcad#1549): faces whose
    /// `face_point_normal` finds the nearest point of a sphere (centre,
    /// radius) and the outward normal there, by face name, as a free-form
    /// face of that shape would (`surfaces` gives such a face as `Other`).
    /// Other faces have no normals.
    pub projected_faces: RefCell<BTreeMap<String, ([f64; 3], f64)>>,
    /// A shape is its bounds for copies at the same place (mitcad#1588):
    /// `face_points` gives the centres of the bounds' six faces (as one
    /// face, the shape's first), `boundary_distances` each point's distance
    /// from the bounds' surface; otherwise both are unsupported.
    pub copies_by_bounds: Cell<bool>,
    /// An extruded region of straight lines is measured exactly (mitcad#6562:
    /// a tube rolled of sheet, open at its seam): its edges, its faces'
    /// points and normals, `points_inside` and `segment_crossings` of a
    /// shape made of it; a cut shape's as before the cut.
    pub prism_profiles: Cell<bool>,
    /// Those extrusions by feature, shared with the workers' forks.
    pub prisms: Arc<Mutex<BTreeMap<FeatureUid, MockPrism>>>,
    /// Narrow gaps between bodies that touch (mitcad#1672): the face pairs
    /// `face_separations` gives for any two shapes (those less than the
    /// distance asked for apart); without them it is unsupported.
    pub face_gaps: RefCell<Option<Vec<mitcad_model_base::kernel::FaceSeparation>>>,
    /// Cuts by the bounds (mitcad#1676): a cut touches only the targets
    /// whose bounds overlap the tool's by volume, as a tool that only meets
    /// a target's face leaves it as it was; the others as without this.
    pub cuts_by_bounds: Cell<bool>,
    /// Joins by the bounds (mitcad#7658): a join touches only the targets
    /// whose bounds overlap the tool's by volume, so that one that reaches
    /// none of them fails, as with the geometry kernel.
    pub joins_by_bounds: Cell<bool>,
    /// Flex routes (mitcad#1713): the problems `flex_route` gives with its
    /// straight route through the nodes; none unless set.
    pub flex_problems: RefCell<Vec<mitcad_model_base::flex::RouteProblem>>,
    /// End ports (mitcad#1713): what `end_port` gives by the name of the
    /// cap face; without one it is unsupported for the face.
    pub end_ports: RefCell<BTreeMap<String, EndPort>>,
    /// Edges `edges` lists after the shape's face pairs, by name, on any
    /// shape that has faces (mitcad#1784: the pieces of an edge a model
    /// change split, which a projection's lost source may have become).
    pub extra_edges: RefCell<Vec<String>>,
    /// With `box_faces`, a box's edges lie on its bounds (mitcad#1814):
    /// `edge_geometry` of an edge between two box sides square to each
    /// other is the line where they meet, along the third axis from the
    /// bounds' least to their most; other edges as without this.
    pub box_edges: Cell<bool>,
    /// With `box_faces` and `box_edges`, an extruded rectangle is a box too
    /// (mitcad#7286, the welds of a frame's members and plates): the sides
    /// of every extrusion made while this is on, its two ends and those of a
    /// part made of it (`end_a`, `end_b`) lie on the bounds, for
    /// `edge_geometry` and `face_point_normal`.
    pub extruded_boxes: Cell<bool>,
    /// The outward normals of those extrusions' sides by face name, shared
    /// with the kernel's forks (a library part is made in one).
    pub extruded_sides: Arc<Mutex<BTreeMap<String, [f64; 3]>>>,
    /// The closed or open pockets of every body for Fill Cavity
    /// (mitcad#1818): what `cavity_pieces` gives below the cap besides the
    /// space round the body.
    pub cavities: RefCell<Vec<MockCavity>>,
    /// Conical faces by name, which `face_cone` gives (mitcad#1768: a
    /// sketch on a cone's side); other faces are not conical.
    pub face_cones: RefCell<BTreeMap<String, mitcad_model_base::kernel::ConeFace>>,
    /// How faces are made of straight lines by name, which `face_rulings`
    /// gives (mitcad#4290: a sketch on a general cone or cylinder); other
    /// faces are unsupported there.
    pub face_rulings: RefCell<BTreeMap<String, mitcad_model_base::kernel::FaceRulings>>,
    /// The regions `face_emboss` was given, with the feature and the
    /// offset (mitcad#4312: the curves of a taper's tops are measured).
    pub face_embossed: RefCell<Vec<(String, Vec<mitcad_model_base::kernel::FaceRegion>, f64)>>,
    /// Remarks of the results of operations (mitcad#1914), as `notes`:
    /// "fillet" -> what the panel points out and its places; `remarks`
    /// gives them for shapes the operation made.
    pub remarks: RemarksByOperation,
    /// STEP files of the component tree (mitcad#1915): `write_step_tree`
    /// writes a tree only when set (it records it in `written_trees`);
    /// otherwise it is unsupported and the model writes the bodies with
    /// `write_file`, as the tests written before it expect.
    pub step_trees: Cell<bool>,
    pub written_trees: RefCell<Vec<(String, Vec<WrittenDefinition>)>>,
    /// For each tree in `written_trees`, each definition's
    /// `body_product` (mitcad#3441).
    pub written_body_products: RefCell<Vec<Vec<bool>>>,
    /// Silhouettes of curved faces by name (mitcad#1909: dimensions to a
    /// curved outline on a drawing's view): what `face_silhouettes` gives
    /// for the face whatever the direction, on a shape that has the face;
    /// `face_silhouettes` of another face is unsupported.
    pub silhouettes: RefCell<BTreeMap<String, Vec<mitcad_model_base::kernel::Curve3>>>,
    /// Booleans of boxes (mitcad#2005: Panelize's slabs): an intersection
    /// is one piece whose bounds are those the target's and the tool's
    /// share (none when they share no volume); a cut by a tool that spans
    /// the target across two axes and reaches past one end of the third
    /// leaves the target's bounds short of the tool, nothing when it spans
    /// the third too; other cuts keep the target's bounds. Faces and edges
    /// as without this.
    pub box_booleans: Cell<bool>,
    /// With `box_booleans`, a box remembers the boxes cut out of it (its
    /// rooms, mitcad#7514) and falls to pieces where they reach across it:
    /// a cabinet cut from a box, its uprights loose once its top and bottom
    /// are off. A cut then works on each part of a shape of several, and
    /// with `box_faces` a room's faces lie on the room.
    pub box_rooms: Cell<bool>,
    /// The rooms of each shape by its history, shared with the workers'
    /// forks.
    pub rooms: Arc<Mutex<BTreeMap<String, Vec<Room>>>>,
    /// The faces' own colours of each body of each `write_file` and of each
    /// body of each `write_step_tree`'s definitions, in order (mitcad#2313).
    pub written_face_colors: RefCell<Vec<Vec<Vec<mitcad_model_base::exchange::FaceColor>>>>,
    /// Curves of free edges (mitcad#2395: a loft's section of a surface
    /// body's free edges): what `opening_curves` gives for the open
    /// boundary at each index of `open_boundaries` (one per face of a
    /// surface body), each bounding that boundary's face; none for others.
    pub free_edge_curves: RefCell<BTreeMap<usize, Vec<mitcad_model_base::kernel::Curve3>>>,
    /// The geometry of each copied open edge (mitcad#6374,
    /// `free_edge_copy`), by the copy's history.
    pub free_edge_copies: RefCell<BTreeMap<String, CurveGeometry>>,
    /// Pieces alike by their bounds (Split for the print bed, mitcad#2691):
    /// `rigid_copies` takes shapes whose bounds have the same size (and
    /// the same number of faces) for copies of the first such shape, moved
    /// from its bounds' lowest corner to theirs.
    pub copies_by_size: Cell<bool>,
    /// Counts solids (mitcad#2810: a Combine's join of bodies that do not
    /// touch): a shape's solids are its parts (those of its parts too),
    /// parts whose bounds meet counted as one, as a union fuses them; a
    /// shape without parts is one. Otherwise only an emptied result is
    /// counted ([`Kernel::solid_count`]). A union then fuses solids whose
    /// bounds meet into one part (mitcad#2986), so that its parts are the
    /// solids counted.
    pub counts_solids: Cell<bool>,
    /// The regions an extrusion or a revolution sweeps together fuse where
    /// they share a piece of a curve, as the kernel fuses touching areas:
    /// one solid of them, without the walls on it (mitcad#7513). Each region
    /// is a solid of its own otherwise.
    pub fuses_regions: Cell<bool>,
    /// Openings in a shape's box (mitcad#3015: a contour's Auto Bottom on
    /// picked edges): rectangles of the XY plane (min, max), the first that
    /// holds a vertical segment's XY deciding, where `segment_crossings`
    /// finds the material below the floor's height only, or none at all
    /// (a floor of None: an opening through the shape).
    pub openings: RefCell<Vec<MockOpening>>,
    /// The boxes that the shapes with a face, by its name, are filled with
    /// (mitcad#7252: a bolt with its head, and a plate with a hole, in one
    /// design), which `segment_crossings` reads before anything else.
    pub filled: RefCell<BTreeMap<String, Vec<BoundingBox>>>,
    /// Extrusions (`extrude`) that fail as one of an invalid profile does:
    /// those that start at one of these offsets from their sketch plane
    /// (mitcad#3009: one copper or silkscreen layer of a board).
    pub extrude_fail_starts: RefCell<Vec<f64>>,
    /// What each `draft` was asked for, one line each (mitcad#3069: a
    /// pattern's or mirror's copies of a draft): `<feature>: <faces> about
    /// <plane>`, the plane a fixed one's `(origin) (normal)` or `face <name>`,
    /// with `, flip` where it pulls the other way.
    pub drafts: RefCell<Vec<String>>,
    /// Adopting a shape (`adopt_shape`, a base feature's body added from
    /// it) keeps the shape's bounds, as a real kernel keeps its geometry
    /// (mitcad#2899: where an imported mesh's triangles stand). Otherwise
    /// an adopted body has the box of one read from its data, as the tests
    /// written before it expect: the mock's B-rep data holds no place
    /// (without `data_holds_bounds`).
    pub adopts_bounds: Cell<bool>,
    /// B-rep data that this kernel wrote (`brep_data`) is read with the
    /// bounds of the shape it was written from (mitcad#7196: a linked
    /// design's bodies where they are there). Otherwise what is read from
    /// data has the box of 10 mm at the origin, whatever was written.
    pub reads_bounds: Cell<bool>,
    /// Those bounds by the data (`reads_bounds`).
    pub written_bounds: RefCell<BTreeMap<Vec<u8>, BoundingBox>>,
    /// B-rep data holds the shape's box, as a real kernel's holds its
    /// geometry (mitcad#7242: where a linked body's overlap is, also once
    /// its design is opened again).
    pub data_holds_bounds: Cell<bool>,
    /// `overlap_volumes` finds no common volume however the boxes meet
    /// (still counted per pair): bodies whose boxes overlap while their
    /// solids stay clear, as meshing gears (mitcad#3048).
    pub clear_overlaps: Cell<bool>,
    /// What `validity_problems` finds in every shape (its keys, as the
    /// OCCT facade gives them; mitcad#3085); None: the mock cannot tell,
    /// as before.
    pub validity_problems: RefCell<Option<Vec<String>>>,
    /// What `boundary_body` reports as left out, and its builder's notes
    /// (mitcad#3166: faces that do not build a closed solid); None: none
    /// left out and no notes, as before.
    pub boundary_left_out: RefCell<Option<(usize, Vec<String>)>>,
    /// With `box_faces` and `box_edges`, `curves_of` an edge of a box
    /// gives the line `edge_geometry` gives, from the shape's bounds now,
    /// and nothing for an edge the shape no longer has (mitcad#3118: a
    /// Blend Curve from an edge's end follows a box's new size); names in
    /// `named_curves` keep theirs.
    pub box_edge_curves: Cell<bool>,
    /// Edges and faces stored as other types (mitcad#3178: a folded
    /// sheet's, stored as splines): what `edge_geometries` and
    /// `face_geometries` list for these names instead, while
    /// `recognised_edge_geometries` and `recognised_face_geometries` read
    /// them as `edge_geometry` and `face_geometry` do; every other item
    /// they read as listed.
    pub stored_curves: RefCell<BTreeMap<String, CurveGeometry>>,
    pub stored_surfaces: RefCell<BTreeMap<String, SurfaceGeometry>>,
    /// The surface types `faces` lists for these names (mitcad#7249: the
    /// walls of a body scaled more one way than another, kept as splines),
    /// while `face_geometry` reads them as `surfaces` has them.
    pub listed_surfaces: RefCell<BTreeMap<String, String>>,
    /// How edges on no line and no circle run (mitcad#6832): the points
    /// `edge_polylines` gives along an edge of this name whose
    /// `edge_geometry` is `CurveGeometry::Other`, its ends among them; its
    /// two ends alone otherwise.
    pub curve_points: RefCell<BTreeMap<String, Vec<[f64; 3]>>>,
    /// Whole outlines of faces by name (mitcad#3337: Panelize's sheet
    /// parts read a panel's face): what `curves_of` gives for such a face
    /// on a shape that has it, before `curves`.
    pub face_outlines: RefCell<BTreeMap<String, Vec<mitcad_model_base::kernel::Curve3>>>,
    /// With `box_faces`, a box's sides are planes to `face_geometry` too
    /// and `curves_of` such a side gives the rectangle of the shape's
    /// bounds on it (mitcad#3337: Panelize's sheet parts read the panel's
    /// face as a conversion does); after `face_outlines`.
    pub box_face_outlines: Cell<bool>,
    /// What `tangent_chains` gives for edges (mitcad#3419: a path
    /// pattern's Tangent Chain), by edge name; empty: the call is
    /// unsupported, as before.
    pub tangent_edge_chains: RefCell<Vec<Vec<String>>>,
    /// Drawings (mitcad#3499): lines in the model (polylines through these
    /// points) that `project_view` gives only when asked for hidden edges
    /// (`ViewSpec::hidden`), as hidden lines: the edges the part hides.
    pub hidden_curves: RefCell<Vec<Vec<[f64; 3]>>>,
    /// Drawings (mitcad#3499): lines in the model that `project_view`
    /// gives only when asked for tangent edges (`ViewSpec::smooth`), as
    /// visible smooth lines: edges between faces that meet tangentially.
    pub tangent_curves: RefCell<Vec<Vec<[f64; 3]>>>,
    /// Drawings (mitcad#3571): lines in the model that `project_view`
    /// gives only when asked for both hidden and tangent edges, as hidden
    /// smooth lines: edges between faces that meet tangentially which the
    /// part hides. The kernel draws those only with both shown.
    pub hidden_tangent_curves: RefCell<Vec<Vec<[f64; 3]>>>,
    /// Drawings (mitcad#4116): each box hollow with walls this thick, so
    /// that `project_view` gives its cavity's twelve edges, which the walls
    /// hide from every side, as hidden lines of that shape when asked for
    /// hidden edges (`ViewSpec::hidden`), at the box's place (an explode
    /// view's too); none: solid boxes, as before.
    pub hollow_walls: Cell<Option<f64>>,
    /// The curves of each `free_curves` call (mitcad#3540: a sketch
    /// written to an IGES file), in the order given.
    pub free_curve_inputs: RefCell<Vec<Vec<mitcad_model_base::kernel::Curve3>>>,
    /// The colour of each body of each `write_step_tree`'s definitions, in
    /// order, with the body's name (mitcad#3677: each part in its body's
    /// look).
    #[allow(clippy::type_complexity)]
    pub written_tree_colors: RefCell<Vec<Vec<(String, Option<[f64; 3]>)>>>,
    /// Paths of edges (mitcad#3981): `path_point` runs along each edge's
    /// `edge_geometry` (a line or a circular arc), the edges in the order
    /// given, each the way it joins the one before; without this, paths
    /// of edges are unsupported.
    pub edge_paths: Cell<bool>,
    /// A sheet holds no solids (mitcad#4049), as the real kernel's
    /// `solids` finds none in an open surface: `solids` of a shape whose
    /// `body_kind` is a sheet is empty. Otherwise a shape without parts is
    /// its own one solid, a sheet too.
    pub sheets_hold_no_solids: Cell<bool>,
    /// Faces laid flat (mitcad#4131): `face_development` gives the one
    /// stored by the face's name, and refuses another face as no cylinder
    /// or cone; `face_bending` gives the Gaussian curvature stored by the
    /// face's name (its size 10), and is unsupported for another face.
    pub face_developments:
        RefCell<BTreeMap<String, mitcad_model_base::sheet_charts::SheetFaceDevelopment>>,
    pub face_bendings: RefCell<BTreeMap<String, f64>>,
    /// Square tubes (mitcad#4373, Mount Component's rivet nuts in a tube's
    /// wall): with a thickness, `segment_crossings` reads every box longer
    /// along z than across as a tube along z with walls this thick (its
    /// ends open), and every other box as a solid box, as `box_faces`
    /// does: a segment across a tube enters and leaves each wall it meets.
    pub square_tube_walls: Cell<Option<f64>>,
    /// With `square_tube_walls`: the tube's inner faces oriented into its
    /// material, as in a solid whose inner loop was not turned (mitcad#4533):
    /// crossing them reads as entering into the cavity and leaving out of it.
    pub square_tube_inner_reversed: Cell<bool>,
    /// Faces an extrusion names otherwise (mitcad#4547: a sketch change
    /// that leaves a side face as pieces its old name is equally like): by
    /// a face's name, the names `extrude` gives in its place, each meeting
    /// every face the old one met.
    pub renamed_faces: RefCell<BTreeMap<String, Vec<String>>>,
    /// With `measures_selections`, `measure` of an edge gives its length:
    /// a line's from `edge_geometry` (with `box_edges`, a box's edge on
    /// its bounds now), a circle's or an arc's radius and length
    /// (mitcad#4708: a Measured Parameter's lengths follow the box).
    pub measures_edge_lengths: Cell<bool>,
    /// Sections that go on past a cancel (mitcad#4163): with a hold,
    /// `continued_section_curves` hands back each body's section once the
    /// test opens it, on a thread of its own, deaf to any cancel (one slow
    /// face of a large assembly); None: Unsupported, and the read cuts with
    /// `section_curves` as before.
    pub continued_section_hold: RefCell<Option<Arc<SectionHold>>>,
    /// The sections `continued_section_curves` left running, or returned
    /// and not taken yet.
    pub continued_sections:
        mitcad_model_base::abandon::ContinuedCalls<Vec<mitcad_model_base::kernel::SectionCurve>>,
    /// Drawings (mitcad#5158: tangent edges per body): each box gives one
    /// tangent line of its own when `project_view` is asked for tangent
    /// edges (`ViewSpec::smooth`), seen, of that shape: across its box at
    /// half its height (z), from its lowest x to its highest at its
    /// lowest y; off: none, as before.
    pub box_tangent_lines: Cell<bool>,
    /// The faces' meshes `face_meshes` gives a shape, by its history,
    /// instead of its box's sides (mitcad#5141: a shaded drawing view of a
    /// counterbored hole beside a fillet).
    pub shape_face_meshes: RefCell<BTreeMap<String, mitcad_model_base::exchange::FaceMeshes>>,
    /// The path each `pipe` call was given, its pieces in order along it,
    /// by the pipe's feature (mitcad#5438: a pipe along a curve of another
    /// component runs along it moved into the pipe's coordinates).
    pub pipe_paths: RefCell<Vec<(FeatureUid, Vec<PathCurve>)>>,
    /// The centre line each `loft` call was given and the auxiliary curve
    /// of each `sweep` call's frame, by the feature (mitcad#5456: a Loft or
    /// a Sweep along a curve of another component runs along it moved into
    /// its coordinates).
    pub guide_paths: RefCell<Vec<(FeatureUid, Vec<PathCurve>)>>,
    /// The path each `sweep` and `sweep_sheet` call was given and each rail
    /// of each `loft` call, by the feature (mitcad#5487: a Surface Sweep and
    /// a Surface Loft along a curve of another component run along it moved
    /// into their coordinates).
    pub swept_paths: RefCell<Vec<(FeatureUid, Vec<PathCurve>)>>,
    /// The chains of curves each `sweep_sheet`, `extrude_sheet` and
    /// `loft_sheet` call was given and the curve sections of each `loft`
    /// call, by the feature (mitcad#7076: curves of another component's
    /// sketch are swept where its link shows them).
    pub swept_chains: RefCell<Vec<(FeatureUid, Vec<Vec<PathCurve>>)>>,
    /// The profiles' frame each `sweep` call was given and that of each
    /// region section of each `loft` call, by the feature (mitcad#7076, as
    /// `swept_chains`).
    pub swept_frames: RefCell<Vec<(FeatureUid, mitcad_model_base::profile::SketchFrame)>>,
    /// The frames of the region sections each `loft` call was given, in
    /// their order, by the feature (mitcad#3553: another component's
    /// regions are lofted where the design shows them).
    pub loft_frames: RefCell<Vec<(FeatureUid, Vec<mitcad_model_base::profile::SketchFrame>)>>,
    /// Points on cylinders (mitcad#5531: Measure's Maximum distance asks
    /// whether its points lie on the picked faces): `face_point_normal` of
    /// a face whose surface in `surfaces` is a cylinder gives the nearest
    /// point of that cylinder, endless along its axis; unsupported without
    /// this, as before.
    pub cylinder_points: Cell<bool>,
    /// Half cylinders by face name (mitcad#5531): with `cylinder_points`,
    /// the face is the half of its cylinder on the side of this direction
    /// (square to the axis) only, its nearest point of a point beyond it on
    /// one of the two lines that bound it.
    pub half_cylinders: RefCell<BTreeMap<String, [f64; 3]>>,
    /// A cosmetic tapering thread over the whole face takes all of the
    /// face, as the OCCT facade's cone does, wider than the face all along
    /// (mitcad#5554: only the cone's face is left, on the original and on
    /// a mirror's or a pattern's copy alike); off: the face stays, as
    /// before. As on the facade, the cone's name then has two pieces: a
    /// flat ring where the cone meets the hole's closed end (`#0`) and the
    /// cone (`#1`), so `face_cones` gives the cone by its piece's name.
    pub taper_takes_whole_face: Cell<bool>,
    /// Keep Appearances of other tools (mitcad#5763): `split_body` by a
    /// face or a body names its cut face after the tool's face, as the
    /// geometry kernel does (`<feature>:split(<tool face>)`, the face's, a
    /// body's first face); otherwise `<feature>:split`, as before.
    pub split_keys: Cell<bool>,
    /// `replace_faces` replaces the faces with one face
    /// `<feature>:replace(<first face>)` (mitcad#5763); unsupported
    /// without this, as before.
    pub replaces_faces: Cell<bool>,
    /// The faces `replace_faces` takes away besides those it is given
    /// (mitcad#6561: a face of the part covered by the new one).
    pub replace_loses: RefCell<Vec<FaceName>>,
    /// With `box_faces`, a box's corners lie on its bounds (mitcad#5789):
    /// `vertex_point` of a vertex not in `vertex_points` whose three faces
    /// are box sides square to each other is the corner of the bounds
    /// where they meet, so that it follows the box's size.
    pub box_vertices: Cell<bool>,
    /// The narrowest strip each `chamfer_keeping_strips` call keeps
    /// (mitcad#5849: an importer's chamfers keep the strips their exact
    /// size leaves).
    pub kept_strips: RefCell<Vec<f64>>,
    /// With `measures_selections`, `box_faces` and `box_edges`, `measure`
    /// of a face gives its boundary (mitcad#6005: Measure's Total boundary
    /// length of one face): the box's edges along it, on its bounds now,
    /// and the holes of `face_holes`.
    pub measures_face_boundaries: Cell<bool>,
    /// By face name, the length of the face's holes added together: such a
    /// face's `measure` gives its Outer (its edges) and Inner (this) apart,
    /// as the kernel does for a face with holes.
    pub face_holes: RefCell<BTreeMap<String, f64>>,
    /// With `measures_selections` (mitcad#6677: an annotation's arrow on
    /// its pick), `measure` of a round face gives its circle
    /// (`face_cylinder`, about the middle of its length), and
    /// `nearest_point` answers: on a circle or an arc of `edge_curves`, on a
    /// round face between its ends, on a planar face within the bounds, on a
    /// body's box. An edge between a round face and a planar one square to
    /// its axis is a circle there, wherever the bounds put that face now.
    pub nearest_points: Cell<bool>,
    /// Faces stored as B-spline surfaces (mitcad#5960):
    /// `face_surface_types` gives each as `spline`, lying on the plane,
    /// cylinder, cone, sphere or torus `surfaces` gives it (a plane when
    /// it gives none), or on none when `surfaces` gives another kind.
    pub spline_faces: RefCell<BTreeSet<String>>,
    /// The box of what `sweep` makes (mitcad#6473: a swept body whose
    /// volume `measures` gives); None: it has none.
    pub swept_bounds: Cell<Option<BoundingBox>>,
    /// The geometry of extruded rectangles and circles (mitcad#6630, the
    /// construction tests' planes, axes and points): with this, shapes keep
    /// the extrusions they are made of ([`MockShape::prisms`]), from which
    /// `face_geometry`, `edge_geometry`, `vertex_point`, `path_point` and
    /// `face_point_normal` answer, `physical_properties` measures the
    /// bounding box, and the kernel has only the operations these tests
    /// use: every other one is unsupported, and it has no forks.
    pub prism_geometry: Cell<Option<PrismGeometry>>,
    /// The kernel of the design import's tests ([`replay`], mitcad#6630):
    /// it measures solids by their histories, and has only the operations
    /// these tests use, every other one unsupported. The settings after
    /// this one are for it; each does nothing by default.
    pub replays: bool,
    /// Mock B-rep history -> the written shape's fingerprint.
    pub fingerprints: RefCell<BTreeMap<String, String>>,
    /// Whether edges have middles ([`replay::edge_point`]), so that the
    /// edge fingerprints of external dumps resolve.
    pub edge_points: bool,
    /// Whether faces are listed with a point each ([`replay::face_point`]),
    /// so that face fingerprints resolve, and can be offset and read as
    /// cylinders.
    pub face_listing: bool,
    /// Whether the solids this kernel's extrusions make come out 3e-4
    /// larger than the same extrusion of another kernel (a marker in their
    /// history), as an extrusion of regions next to the file's would.
    pub skew: bool,
    /// Whether solids without copies of a pattern all measure the same, so
    /// that only patterns tell extrusions of different regions apart.
    pub alike: bool,
    /// Whether the kernel lists the faces a body has and others lack
    /// (`Kernel::new_faces`): by their names without feature numbers, a
    /// point each ([`replay::face_point`]), so that a skewed body lies on
    /// the stored one (mitcad#283).
    pub lists_new_faces: bool,
    /// Whether the solids this kernel's fillets make come out 3e-4 larger
    /// (as `skew` for extrusions): an approximation of the file's own kind
    /// that the bodies after them carry (mitcad#283).
    pub skew_fillets: bool,
    /// Whether this kernel's fillets carry a marker (`≈` in their history)
    /// that makes them measure `fillet_noise` mm³ more than they bound, as
    /// a stored rounding whose edges lie off its faces measures
    /// (mitcad#235).
    pub noisy_fillets: bool,
    /// mm³ this kernel's fillets take from their body, where given (else
    /// their volume comes from their history as other solids').
    pub fillet_takes: Option<f64>,
    pub fillet_noise: f64,
    /// mm³ this kernel's fillets (with `fillet_takes`) leave on their body
    /// beyond what they should take, marked `∆` in their history: a result
    /// that deviates from the file's in its volume only (mitcad#379).
    pub fillet_off: f64,
    /// The slack `Kernel::changed_volume` gives, where it measures at all:
    /// the change as the bodies' volumes, noise left out.
    pub change_slack: Option<f64>,
    /// mm³ this kernel's joins add to the bodies they join, where given
    /// (else their volume comes from their history as other solids').
    pub join_adds: Option<f64>,
    /// Whether the solids this kernel's joins make come out 3e-4 larger (as
    /// `skew` for extrusions): a join that comes only within the tolerance
    /// of its state (mitcad#6465).
    pub skew_joins: bool,
    /// Whether an edge's middle ([`replay::edge_point`]) lies on the shapes
    /// that have the edge, so that the edges a history state lost are
    /// found; without it no edge's middle lies on any shape.
    pub edges_bound: bool,
    /// The fillets this kernel and its forks are asked for, where kept
    /// (mitcad#6804).
    pub fillets: Option<Arc<replay::FilletLog>>,
    /// Runs in each kernel call of this name ("extrude_feature", "fillet",
    /// "offset_faces", "mass_properties", "transform_shape") before it is
    /// made: a call that blocks or takes long (mitcad#68, mitcad#69,
    /// mitcad#71, mitcad#82). A kernel with a hook has no forks.
    pub on_call: RefCell<Option<(&'static str, replay::CallHook)>>,
    /// How many of the next extrusions fail as an operation whose
    /// allocation failed does (mitcad#80). A kernel with some left has no
    /// forks.
    pub extrusions_out_of_memory: Cell<usize>,
    /// Extrusions that take long, every time (mitcad#78).
    pub slow: Option<replay::SlowExtrusions>,
    /// How many slow extrusions this kernel was asked for (not its forks).
    pub slow_calls: Cell<usize>,
    /// How many slow extrusions began, and how many were cut short by a
    /// request to stop, in this kernel and its forks (mitcad#95).
    pub began: Arc<AtomicUsize>,
    pub stopped: Arc<AtomicUsize>,
    /// Whether extrusions against the sketch's normal differ from those
    /// along it (a marker in their history; the mock kernel's are alike),
    /// and partial revolves turned one way about their axis line from those
    /// turned the other (their axis direction in their history, mitcad#4648:
    /// the model turns a negative angle about the reversed axis, and the
    /// mock's revolves of one angle are alike whichever way they turn).
    pub directed: bool,
    /// Whether a shape moved without copying (`transform_shape` without an
    /// instance) measures as the shape it was, its centre moved by the
    /// translation, as a rigid motion keeps a solid's measures (mitcad#465).
    pub rigid: bool,
    /// Shapes whose history contains this are invalid for the kernel's
    /// checker (`Kernel::is_valid`), the others valid; None: no checker.
    pub invalid: Option<&'static str>,
    /// How many times a replaying kernel was asked to classify points
    /// (probing regions against the history, mitcad#181), in this kernel
    /// and its forks; it does not classify them.
    pub probes: Arc<AtomicUsize>,
    /// Faces (by the start of their names) whose normal (with
    /// `face_listing`) points along -x instead of +x: a face lying on
    /// another one and facing the other way, as the split faces of a
    /// split's two pieces (mitcad#4383).
    pub facing_back: Vec<String>,
    /// Whether every solid measures as a block of [`replay::BORES_BLOCK`]
    /// (volume, area) with the bores of its holes cut out (each hole's
    /// diameter and depth, a mark in the hole tool's history), so that
    /// holes of another diameter measure apart by their bores (mitcad#4835:
    /// a tapped hole's bores widened by 4 µm).
    pub bores: bool,
    /// The volume (mm³) and area (mm²) of every solid with `bores` before
    /// its holes, in place of [`replay::BORES_BLOCK`]: a large body, on
    /// which a tapped hole's widening is below the measures' noise relative
    /// to the body (mitcad#4898).
    pub bores_block: Option<(f64, f64)>,
    /// Whether a replaying kernel lays out sketch texts as the mock kernel
    /// does (`Kernel::font_glyphs`), so that a text's letters bound regions
    /// (mitcad#5404: a text embossed); without it texts have no outlines.
    pub fonts: bool,
    /// Whether every solid measures as the prisms of its extrusions together
    /// (a mark in their history, the regions' bounds times the distance), so
    /// that a join's state adds its tool's volume (mitcad#6282).
    pub prism_volumes: bool,
    /// Where what each `sweep`, `sweep_sheet` and `loft` call was given lies,
    /// by the feature, in the order of the calls (mitcad#7083: a region of
    /// another component's sketch beside a path along it).
    pub given_outlines: RefCell<Vec<(FeatureUid, GivenOutlines)>>,
    /// The cones `end_cones` gives for every cylinder of a side
    /// (mitcad#6703: a countersink at the end of a thread), with whether
    /// they are in bores; none otherwise.
    pub end_cones: RefCell<Vec<(bool, mitcad_model_base::analysis::EndCone)>>,
    /// How far faces reach along an axis, by name: what `faces_along`
    /// gives for those of them the shape has; unsupported without any
    /// (mitcad#6703).
    pub spans_along: RefCell<BTreeMap<String, [f64; 2]>>,
    /// The cone of a face on one shape, by the shape's history and the face's
    /// name, with how far the face reaches from the apex along the cone's
    /// axis: before `face_cones` and `spans_along`, for what a later feature
    /// left of a tapering thread's cone (mitcad#7638).
    pub shape_cones: RefCell<BTreeMap<(String, String), MockCone>>,
    /// With `copies_by_bounds`: boxes `points_inside` takes as outside
    /// every shape, the voids a cut leaves that a shape's bounds do not
    /// show (Bend Board's kerfs). A segment not along Z crosses their walls
    /// too (mitcad#7246).
    pub hollows: RefCell<Vec<BoundingBox>>,
    /// The points `edge_polylines` gives along an edge, by its name, in
    /// place of its `edge_geometry`'s ends (mitcad#6952: a closed edge that
    /// runs out over an arc and back).
    pub sampled_edges: RefCell<BTreeMap<String, Vec<[f64; 3]>>>,
    /// Drawings (mitcad#6952): `drawn_curves` of the first shape drawn,
    /// named as its lines, so that a view's line choices reach them.
    pub body_curves: RefCell<Vec<Vec<[f64; 3]>>>,
    /// Whether sheets can have bends (mitcad#6945: a flange's length and
    /// width read from the sheet's state): `sheet_shape` makes one solid of
    /// flat panels and cylindrical bends, and `sheet_trim_domain` answers
    /// for a cut that takes nothing off, as a flange's At Edge. Other cuts
    /// stay unsupported, and without this both do for a bend.
    pub bent_sheets: bool,
    /// The profiles each `sweep` and `sweep_sheet` call and the sections
    /// each `loft` and `loft_sheet` call was given, in order, by the feature
    /// (mitcad#7079: curves of another component as a profile lie where the
    /// design shows them).
    pub given_profiles: RefCell<Vec<(FeatureUid, Vec<GivenProfile>)>>,
    /// `face_name_lists` gives the names of each face, as `faces` lists
    /// them (mitcad#7297); otherwise it is unsupported and they are read
    /// through `faces`. Either read fails with its name in `fail`.
    pub names_faces: Cell<bool>,
    /// Faces, by their names, that `faces` and `face_name_lists` list
    /// without a name (mitcad#7297), as the kernel lists a face it could
    /// not name.
    pub unnamed_faces: RefCell<BTreeSet<String>>,
    /// How often `faces`, `face_geometries` and `face_name_lists` were
    /// asked, by the call's name, in this kernel and its forks
    /// (mitcad#7297).
    pub face_reads: Arc<Mutex<BTreeMap<&'static str, usize>>>,
    /// 3D annotations in STEP files (mitcad#7236): for each tree in
    /// `written_trees`, each definition's annotations and the views.
    pub written_annotations: RefCell<Vec<WrittenAnnotations>>,
    /// What `write_step_tree` says it did not write as data.
    pub unwritten: RefCell<Vec<mitcad_model_base::step_annotations::Unwritten>>,
    /// The annotations of files by path, which `read_annotated_file`
    /// gives with what `read_file_structure` reads.
    pub file_annotations: RefCell<BTreeMap<String, ReadAnnotations>>,
    /// How often the tight box of a shape was asked for (`bounding_box`;
    /// `enclosing_box` gives the same box without counting, mitcad#7744).
    pub tight_boxes: Cell<usize>,
}

/// Each definition's annotations of a tree written, and its views
/// ([`MockKernel::written_annotations`]).
pub type WrittenAnnotations = (
    Vec<Vec<mitcad_model_base::step_annotations::FileAnnotation>>,
    Vec<mitcad_model_base::step_annotations::FileView>,
);

/// A file's annotations ([`MockKernel::file_annotations`]).
#[derive(Debug, Clone, Default)]
pub struct ReadAnnotations {
    /// Each with its part.
    pub annotations: Vec<(usize, mitcad_model_base::step_annotations::FileAnnotation)>,
    pub pictures_only: usize,
    pub left_out: Vec<String>,
}

/// A profile or a section a sweep or a loft was given
/// ([`MockKernel::given_profiles`]), where it lies in space.
#[derive(Debug, Clone, PartialEq)]
pub struct GivenProfile {
    /// A region's frame's normal, a chain's plane's where it has one.
    pub normal: Option<[f64; 3]>,
    /// A region's outer outline, or the ends of a chain's open curves in
    /// order; a point by itself.
    pub points: Vec<[f64; 3]>,
}

impl GivenProfile {
    fn region(
        frame: &mitcad_model_base::profile::SketchFrame,
        region: &mitcad_model_base::profile::ProfileRegion,
    ) -> Self {
        Self {
            normal: Some(frame.normal()),
            points: region
                .polygons()
                .first()
                .map(|outline| outline.iter().map(|p| frame.point(*p)).collect())
                .unwrap_or_default(),
        }
    }

    fn chain(curves: &[PathCurve], normal: Option<[f64; 3]>) -> Self {
        Self {
            normal,
            points: curves
                .iter()
                .filter_map(|piece| mitcad_model_base::curves::curve_ends(&piece.curve))
                .flat_map(|(a, b)| [a, b])
                .collect(),
        }
    }
}

/// A definition of a tree `write_step_tree` wrote ([`MockKernel::step_trees`],
/// mitcad#1915): its name, its bodies' names and placements, and its
/// instances.
#[derive(Debug, Clone, PartialEq)]
pub struct WrittenDefinition {
    pub name: String,
    pub bodies: Vec<(String, Vec<mitcad_model_base::exchange::BodyPlacement>)>,
    pub instances: Vec<mitcad_model_base::exchange::ExportInstance>,
}

/// [`MockKernel::remarks`]: by operation, a remark and its places.
pub type RemarksByOperation =
    RefCell<BTreeMap<&'static str, (String, Vec<mitcad_model_base::notice::NoticePlace>)>>;

/// A pocket of a body for [`MockKernel::cavities`] (mitcad#1818): the
/// body's faces round it, its bounds, and whether it opens out of the body
/// (it then reaches the bottom of the box below the cap).
#[derive(Debug, Clone, PartialEq)]
pub struct MockCavity {
    pub walls: Vec<FaceName>,
    pub bounds: BoundingBox,
    pub open: bool,
}

/// A whole round face of a mock body ([`MockKernel::round_faces`],
/// mitcad#1265): a cylinder (`top_radius == radius`) or a cone between two
/// circles about `axis`, the seam a line on it from the low circle's point
/// in the direction `seam` to the high one's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoundFace {
    /// The centre of the low circle.
    pub base: [f64; 3],
    /// A unit vector from the low circle to the high one.
    pub axis: [f64; 3],
    /// A unit vector at right angles to `axis`: where the seam is.
    pub seam: [f64; 3],
    pub radius: f64,
    pub top_radius: f64,
    pub height: f64,
}

impl RoundFace {
    /// A cylinder of `radius` and `height` standing on `base` along +Z, its
    /// seam toward `seam`.
    pub fn cylinder(base: [f64; 3], radius: f64, height: f64, seam: [f64; 3]) -> Self {
        RoundFace {
            base,
            axis: [0.0, 0.0, 1.0],
            seam,
            radius,
            top_radius: radius,
            height,
        }
    }

    fn at(&self, angle: f64, high: bool) -> [f64; 3] {
        let side = mitcad_vec3::cross(self.axis, self.seam);
        let (r, h) = if high {
            (self.top_radius, self.height)
        } else {
            (self.radius, 0.0)
        };
        std::array::from_fn(|k| {
            self.base[k]
                + r * (angle.cos() * self.seam[k] + angle.sin() * side[k])
                + h * self.axis[k]
        })
    }

    /// The generator line at `angle` from the seam.
    fn generator(&self, angle: f64) -> mitcad_model_base::kernel::Curve3 {
        mitcad_model_base::kernel::Curve3::Line {
            start: self.at(angle, false),
            end: self.at(angle, true),
        }
    }

    /// Its edges as the OCCT facade lists them: the low circle, the high
    /// one, the seam.
    pub fn boundary(&self) -> Vec<mitcad_model_base::kernel::Curve3> {
        let circle = |radius: f64, height: f64| mitcad_model_base::kernel::Curve3::Conic {
            center: std::array::from_fn(|k| self.base[k] + height * self.axis[k]),
            normal: self.axis,
            x_axis: self.seam,
            major: radius,
            minor: radius,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        };
        vec![
            circle(self.radius, 0.0),
            circle(self.top_radius, self.height),
            self.generator(0.0),
        ]
    }

    /// Seen along `direction`: its circles, the generators along which its
    /// normal `h e(u) - (top_radius - radius) axis` (`e(u)` the unit vector
    /// at the angle u from the seam) is at right angles to `direction`,
    /// and the seam only when it is one of them and not seen end on.
    pub fn outline(&self, direction: [f64; 3]) -> Vec<mitcad_model_base::kernel::Curve3> {
        use mitcad_vec3::{cross, dot, norm};
        let side = cross(self.axis, self.seam);
        let (dx, dy, dz) = (
            dot(direction, self.seam),
            dot(direction, side),
            dot(direction, self.axis),
        );
        let rho = dx.hypot(dy);
        let slope = (self.top_radius - self.radius) / self.height;
        let mut out = self.boundary();
        let seam = out.pop();
        let mut angles = Vec::new();
        if rho > 1e-12 {
            let k = slope * dz / rho;
            if k.abs() <= 1.0 {
                let phi = dy.atan2(dx);
                let turn = k.acos();
                angles.push(phi - turn);
                angles.push(phi + turn);
            }
        }
        // The seam (angle 0) on the outline and seen as a line.
        let seam_on = angles.iter().any(|a| a.sin().abs() < 1e-9 && a.cos() > 0.0);
        let along: [f64; 3] = std::array::from_fn(|k| {
            (self.top_radius - self.radius) * self.seam[k] + self.height * self.axis[k]
        });
        let end_on = norm(cross(along, direction)) <= 1e-9 * norm(along);
        if seam_on && !end_on {
            out.extend(seam);
        }
        for angle in angles {
            let line = self.generator(angle);
            if let mitcad_model_base::kernel::Curve3::Line { start, end } = &line {
                let d: [f64; 3] = std::array::from_fn(|k| end[k] - start[k]);
                if norm(cross(d, direction)) > 1e-9 * norm(d) {
                    out.push(line);
                }
            }
        }
        out
    }
}

/// How many of a mock kernel's slow reads ([`MockKernel::read_waits_for_cancel`])
/// began their transfer under a monitor (mitcad#2977), shared with a test's
/// other thread: a memory guard's readings or a user's cancel can wait for
/// the read to run instead of guessing its time, so that the read is
/// stopped inside, not before it begins.
#[derive(Debug, Default)]
pub struct ReadsBegun {
    count: Mutex<usize>,
    changed: Condvar,
}

impl ReadsBegun {
    /// How many reads began so far.
    pub fn count(&self) -> usize {
        *self.count.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until `count` reads began, at most `patience`; whether they did.
    pub fn wait_for(&self, count: usize, patience: Duration) -> bool {
        let begun = self.count.lock().unwrap_or_else(PoisonError::into_inner);
        let (begun, _) = self
            .changed
            .wait_timeout_while(begun, patience, |begun| *begun < count)
            .unwrap_or_else(PoisonError::into_inner);
        *begun >= count
    }

    fn begin(&self) {
        *self.count.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.changed.notify_all();
    }
}

/// Holds a mock kernel's slow sections ([`MockKernel::continued_section_hold`],
/// mitcad#4163) until the test opens it: a read that returns while they are
/// held did not wait for them, however busy the machine is.
#[derive(Debug, Default)]
pub struct SectionHold {
    state: Mutex<SectionHoldState>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct SectionHoldState {
    begun: usize,
    open: bool,
    outwaited: bool,
}

impl SectionHold {
    /// How long a section waits to be opened, so that a read that does wait
    /// for it fails its test instead of hanging it.
    const PATIENCE: Duration = Duration::from_secs(60);

    fn state(&self) -> std::sync::MutexGuard<'_, SectionHoldState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until a section began, at most a minute; whether one
    /// did.
    pub fn wait_begun(&self) -> bool {
        let (state, _) = self
            .changed
            .wait_timeout_while(self.state(), Self::PATIENCE, |state| state.begun == 0)
            .unwrap_or_else(PoisonError::into_inner);
        state.begun > 0
    }

    /// Whether every section that began is still held: none was opened or
    /// gave up waiting.
    pub fn holds(&self) -> bool {
        let state = self.state();
        state.begun > 0 && !state.open && !state.outwaited
    }

    /// Lets the held sections return, and the later ones at once.
    pub fn open(&self) {
        self.state().open = true;
        self.changed.notify_all();
    }

    /// A section begins and waits (on the call's thread).
    fn wait_open(&self) {
        let mut state = self.state();
        state.begun += 1;
        self.changed.notify_all();
        let (mut state, _) = self
            .changed
            .wait_timeout_while(state, Self::PATIENCE, |state| !state.open)
            .unwrap_or_else(PoisonError::into_inner);
        if !state.open {
            state.outwaited = true;
        }
    }
}

/// What a mock kernel and its forks did, and on which threads (the
/// recompute's workers, mitcad#842): each operation as it is called and
/// each extrusion as it begins and ends, with its feature and the thread's
/// name. The extrusions of the features `together` wait, each, until all
/// of them have begun or `patience` has passed, so that a test can tell
/// that they ran at the same time ([`WorkerLog::met`]).
#[derive(Debug, Default)]
pub struct WorkerLog {
    events: Mutex<Vec<WorkerEvent>>,
    together: BTreeSet<FeatureUid>,
    patience: Duration,
    begun: Mutex<BTreeSet<FeatureUid>>,
    all_begun: Condvar,
    met: Mutex<BTreeSet<FeatureUid>>,
}

/// An entry of a [`WorkerLog`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerEvent {
    /// The operation (`extrude`, `join`, ...), or `extrusion begins` and
    /// `extrusion ends`.
    pub op: &'static str,
    /// An extrusion's feature.
    pub feature: Option<FeatureUid>,
    /// The name of the thread (`mitcad-recompute-worker` on a recompute's
    /// workers).
    pub thread: String,
}

impl WorkerLog {
    /// A log whose extrusions of `together` wait for one another, each at
    /// most `patience`.
    pub fn together(features: impl IntoIterator<Item = FeatureUid>, patience: Duration) -> Self {
        Self {
            together: features.into_iter().collect(),
            patience,
            ..Self::default()
        }
    }

    /// Everything logged so far, in order.
    pub fn events(&self) -> Vec<WorkerEvent> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The extrusions of `together` that began while all the others had
    /// begun too: evaluated at the same time.
    pub fn met(&self) -> BTreeSet<FeatureUid> {
        self.met
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn push(&self, op: &'static str, feature: Option<FeatureUid>) {
        let thread = std::thread::current().name().unwrap_or("").to_owned();
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(WorkerEvent {
                op,
                feature,
                thread,
            });
    }

    fn extrusion_begins(&self, feature: FeatureUid) {
        self.push("extrusion begins", Some(feature));
        if !self.together.contains(&feature) {
            return;
        }
        let mut begun = self.begun.lock().unwrap_or_else(PoisonError::into_inner);
        begun.insert(feature);
        self.all_begun.notify_all();
        let (begun, _) = self
            .all_begun
            .wait_timeout_while(begun, self.patience, |seen| !self.together.is_subset(seen))
            .unwrap_or_else(PoisonError::into_inner);
        if self.together.is_subset(&begun) {
            self.met
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(feature);
        }
    }
}

/// The solids of a shape as [`MockKernel::counts_solids`] counts them
/// (mitcad#2810): its innermost parts, those whose bounds meet (within
/// 1e-9) one solid, as a union fuses bodies that overlap or touch.
fn fused_solids(shape: &MockShape) -> usize {
    let mut solids = Vec::new();
    leaves(shape, &mut solids);
    meeting_groups(&solids).len()
}

/// The innermost parts of a shape (itself when it has none).
fn leaves<'s>(shape: &'s MockShape, out: &mut Vec<&'s MockShape>) {
    if shape.parts.is_empty() {
        out.push(shape);
    } else {
        for part in &shape.parts {
            leaves(part, out);
        }
    }
}

/// The groups of solids whose bounds meet (within 1e-9), as indices into
/// `solids`, in the order of their first solid.
fn meeting_groups(solids: &[&MockShape]) -> Vec<Vec<usize>> {
    // Each solid's group by the first of it.
    let mut group: Vec<usize> = (0..solids.len()).collect();
    fn root(group: &[usize], mut i: usize) -> usize {
        while group[i] != i {
            i = group[i];
        }
        i
    }
    for i in 0..solids.len() {
        for j in i + 1..solids.len() {
            if let (Some(a), Some(b)) = (solids[i].bounds, solids[j].bounds)
                && a.overlaps(&b, 1e-9)
            {
                let (ri, rj) = (root(&group, i), root(&group, j));
                group[ri.max(rj)] = ri.min(rj);
            }
        }
    }
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for i in 0..solids.len() {
        let r = root(&group, i);
        match groups.iter_mut().find(|(g, _)| *g == r) {
            Some((_, members)) => members.push(i),
            None => groups.push((r, vec![i])),
        }
    }
    groups.into_iter().map(|(_, members)| members).collect()
}

/// The solids a union of `shapes` leaves when [`MockKernel::counts_solids`]
/// (mitcad#2986): each group of meeting solids one, the solid itself when
/// alone, else their merge (`unite(…)`).
fn fused_groups(shapes: &[&MockShape]) -> Vec<MockShape> {
    let mut solids = Vec::new();
    for shape in shapes {
        leaves(shape, &mut solids);
    }
    meeting_groups(&solids)
        .into_iter()
        .map(|members| {
            if let [one] = members[..] {
                return solids[one].clone();
            }
            let members: Vec<&MockShape> = members.iter().map(|i| solids[*i]).collect();
            let history: Vec<&str> = members.iter().map(|s| s.history.as_str()).collect();
            MockShape::merged(format!("unite({})", history.join(",")), &members, &[])
        })
        .collect()
}

/// The solids that sweeping regions together leaves with
/// [`MockKernel::fuses_regions`]: `parts`, one for each region, those with a
/// wall in common one solid without it.
fn fused_regions(parts: Vec<MockShape>) -> Vec<MockShape> {
    let mut solids: Vec<MockShape> = Vec::new();
    for part in parts {
        let mut solid = part;
        while let Some(at) = solids
            .iter()
            .position(|other| other.faces.iter().any(|f| solid.faces.contains(f)))
        {
            let other = solids.remove(at);
            let shared: Vec<FaceName> = other
                .faces
                .iter()
                .filter(|f| solid.faces.contains(f))
                .cloned()
                .collect();
            solid = MockShape::merged(other.history.clone(), &[&other, &solid], &shared);
        }
        solids.push(solid);
    }
    solids
}

/// An operation's result made empty ([`MockKernel::empty_results`],
/// mitcad#1273).
fn emptied(shape: &MockShape) -> MockShape {
    MockShape {
        history: format!("empty({})", shape.history),
        faces: Vec::new(),
        edges: Vec::new(),
        bounds: None,
        parts: Vec::new(),
        prisms: Vec::new(),
    }
}

/// A cut or an intersection of boxes ([`MockKernel::box_booleans`]).
fn box_boolean(
    op: BooleanOp,
    targets: &[&MockShape],
    tool: &MockShape,
    lost: &[FaceName],
) -> BooleanOutput<MockShape> {
    const EPS: f64 = 1e-9;
    let verb = if op == BooleanOp::Cut {
        "cut"
    } else {
        "common"
    };
    let mut pieces = Vec::new();
    let mut touched = Vec::with_capacity(targets.len());
    for (i, target) in targets.iter().enumerate() {
        let (Some(t), Some(b)) = (target.bounds, tool.bounds) else {
            touched.push(false);
            continue;
        };
        let min: [f64; 3] = std::array::from_fn(|k| t.min[k].max(b.min[k]));
        let max: [f64; 3] = std::array::from_fn(|k| t.max[k].min(b.max[k]));
        let shared = (0..3).all(|k| max[k] - min[k] > EPS);
        touched.push(shared);
        if !shared {
            continue;
        }
        let bounds = if op == BooleanOp::Intersect {
            Some(BoundingBox { min, max })
        } else {
            let spans = |k: usize| b.min[k] <= t.min[k] + EPS && b.max[k] >= t.max[k] - EPS;
            match (0..3).filter(|k| !spans(*k)).collect::<Vec<_>>()[..] {
                [] => None,
                [k] => {
                    let mut left = t;
                    if b.min[k] <= t.min[k] + EPS {
                        left.min[k] = b.max[k];
                    } else if b.max[k] >= t.max[k] - EPS {
                        left.max[k] = b.min[k];
                    }
                    Some(left)
                }
                _ => Some(t),
            }
        };
        let Some(bounds) = bounds else {
            continue;
        };
        let history = format!("{verb}({},{})", target.history, tool.history);
        let mut shape = MockShape::merged(history, &[target, tool], lost);
        shape.bounds = Some(bounds);
        pieces.push(BooleanPiece {
            shape,
            sources: vec![i],
        });
    }
    BooleanOutput { pieces, touched }
}

/// The bounds of what of `b` lies on or below the plane through `point`
/// with the normal `normal` (the corners kept and where the box's edges
/// cross the plane); None when nothing is left.
fn clipped(b: &BoundingBox, point: [f64; 3], normal: [f64; 3]) -> Option<BoundingBox> {
    let side = |p: [f64; 3]| (0..3).map(|i| (p[i] - point[i]) * normal[i]).sum::<f64>();
    let corners: Vec<[f64; 3]> = b.corners().collect();
    let mut kept: Vec<[f64; 3]> = corners
        .iter()
        .copied()
        .filter(|c| side(*c) <= 1e-9)
        .collect();
    for (i, a) in corners.iter().enumerate() {
        for (j, c) in corners.iter().enumerate().skip(i + 1) {
            // An edge: corners that differ in one axis.
            if (i ^ j).count_ones() != 1 {
                continue;
            }
            let (sa, sc) = (side(*a), side(*c));
            if (sa < 0.0 && sc > 0.0) || (sa > 0.0 && sc < 0.0) {
                let t = sa / (sa - sc);
                kept.push(std::array::from_fn(|k| a[k] + (c[k] - a[k]) * t));
            }
        }
    }
    let first = *kept.first()?;
    Some(kept.iter().fold(
        BoundingBox {
            min: first,
            max: first,
        },
        |acc, p| BoundingBox {
            min: std::array::from_fn(|k| acc.min[k].min(p[k])),
            max: std::array::from_fn(|k| acc.max[k].max(p[k])),
        },
    ))
}

impl MockShape {
    /// A body of `faces` faces in a ring, as an importer would build it;
    /// `history` "mesh..." makes a mesh body.
    pub fn imported(history: &str, faces: usize) -> MockShape {
        let face =
            |i: usize| FaceName::new(FeatureUid(0), "import", Some(RoleKey::Index(i as u32)));
        MockShape {
            history: history.to_owned(),
            faces: (0..faces).map(face).collect(),
            edges: (0..faces)
                .map(|i| (face(i), face((i + 1) % faces)))
                .collect(),
            bounds: Some(BoundingBox {
                min: [0.0; 3],
                max: [10.0; 3],
            }),
            parts: Vec::new(),
            prisms: Vec::new(),
        }
    }
}

impl MockKernel {
    /// The operations this kernel has, by their names in [`Kernel`], when a
    /// setting that stands for a smaller kernel limits them; None: all.
    fn operations(&self) -> Option<&'static [&'static str]> {
        if self.replays {
            return Some(replay::OPERATIONS);
        }
        self.prism_geometry.get().map(|_| prisms::OPERATIONS)
    }

    /// Whether a setting limits this kernel to operations other than this.
    fn lacks(&self, operation: &'static str) -> bool {
        self.operations()
            .is_some_and(|offers| !offers.contains(&operation))
    }

    /// Refuses `operation` as unsupported, before it counts as a call, when
    /// this kernel [lacks](Self::lacks) it (mitcad#6630), so that a test
    /// sees what the model does with a kernel without it. `what` is what
    /// the default method of [`Kernel`] calls it. Every method below that a
    /// kernel may leave out begins with this.
    fn offered(&self, operation: &'static str, what: &'static str) -> Result<(), KernelError> {
        if self.lacks(operation) {
            return Err(KernelError::Unsupported(what));
        }
        Ok(())
    }

    fn call(&self, op: &'static str) -> Result<(), KernelError> {
        *self.calls.borrow_mut().entry(op).or_default() += 1;
        if let Some(log) = &*self.workers.borrow() {
            log.push(op, None);
        }
        if let Some((on, monitor)) = &*self.cancel_on.borrow()
            && *on == op
        {
            monitor.cancel();
        }
        if self.stop_on_cancel.get()
            && self
                .interrupt
                .borrow()
                .as_ref()
                .is_some_and(|monitor| monitor.is_cancelled())
        {
            return Err(KernelError::failed(format!(
                "{op}: the operation was canceled"
            )));
        }
        if self.out_of_memory.borrow().contains(op) {
            Err(KernelError::failed(format!(
                "{op}: {}",
                KernelError::OUT_OF_MEMORY
            )))
        } else if let Some(text) = self.fail_text.borrow().get(op) {
            Err(KernelError::failed(text.clone()))
        } else if self.fail.borrow().contains(op) {
            Err(KernelError::failed(format!("{op} failed")))
        } else {
            Ok(())
        }
    }

    pub fn count(&self, op: &str) -> usize {
        self.calls.borrow().get(op).copied().unwrap_or(0)
    }

    /// The transfer of a file's read ([`MockKernel::read_waits_for_cancel`]):
    /// waits for the cancel, and fails once there is one.
    fn read_transfer(&self) -> Result<(), KernelError> {
        if !self.read_waits_for_cancel.get() {
            return Ok(());
        }
        let Some(monitor) = self.interrupt.borrow().clone() else {
            return Ok(());
        };
        self.reads_begun.begin();
        if Self::cancelled_in_time(&monitor) {
            Err(KernelError::failed("read: the operation was canceled"))
        } else {
            Ok(())
        }
    }

    /// Waits for the monitor's cancel, 30 s at most: whether it came.
    fn cancelled_in_time(monitor: &RecomputeMonitor) -> bool {
        let start = std::time::Instant::now();
        while !monitor.is_cancelled() && start.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(5));
        }
        monitor.is_cancelled()
    }

    /// The recompute's workers (mitcad#842, `workers`): an extrusion of
    /// `feature` begins, or ends.
    fn extrusion_begins(&self, feature: FeatureUid) {
        if let Some(log) = &*self.workers.borrow() {
            log.extrusion_begins(feature);
        }
    }

    fn extrusion_ends(&self, feature: FeatureUid) {
        if let Some(log) = &*self.workers.borrow() {
            log.push("extrusion ends", Some(feature));
        }
    }

    /// Measure (mitcad#646, `measures_selections`): the planes of an
    /// extrusion's faces on the region's lines, their normals away from
    /// `centre` (the region's middle in the sketch).
    fn keep_side_planes(
        &self,
        spec: &ExtrudeSpec<'_>,
        region: &mitcad_model_base::profile::ProfileRegion,
        centre: [f64; 2],
    ) {
        use mitcad_vec3::{cross, dot, sub, unit};
        let middle = spec.frame.point(centre);
        for segment in region.loops.iter().flat_map(|l| &l.segments) {
            let mitcad_model_base::profile::SegmentGeometry::Line { start, end } =
                &segment.geometry
            else {
                continue;
            };
            let origin = spec.frame.point(*start);
            let along = sub(spec.frame.point(*end), origin);
            let Some(mut normal) = unit(cross(along, spec.direction)) else {
                continue;
            };
            if dot(normal, sub(origin, middle)) < 0.0 {
                normal = normal.map(|v| -v);
            }
            let name = FaceName::side(spec.feature, segment.key.clone()).to_string();
            if self.extruded_boxes.get() {
                self.extruded_sides
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(name.clone(), normal);
            }
            if self.measures_selections.get() {
                self.side_planes
                    .borrow_mut()
                    .insert(name, Plane { origin, normal });
            }
        }
    }

    /// Measure (mitcad#646): a selection's box and, for a planar face, its
    /// plane, in the coordinates of `shape`: a face's box flattened onto its
    /// plane when the plane is square to an axis. A shape `transform_shape`
    /// made is measured on the shape it was moved from, then moved.
    fn selection_box(
        &self,
        shape: &MockShape,
        name: Option<&mitcad_model_base::topo::TopoName>,
    ) -> Result<(BoundingBox, Option<Plane>), KernelError> {
        let source = self
            .moved
            .borrow()
            .iter()
            .rev()
            .find(|(result, _, _)| result == shape)
            .map(|(_, source, t)| (source.clone(), *t));
        if let Some((source, t)) = source {
            let (bounds, plane) = self.selection_box(&source, name)?;
            let plane = plane.map(|p| Plane {
                origin: t.apply_point(p.origin),
                normal: t.apply_vector(p.normal),
            });
            return Ok((moved_bounds(&bounds, &t), plane));
        }
        let bounds = shape.bounds.ok_or(KernelError::failed("no bounds"))?;
        let Some(mitcad_model_base::topo::TopoName::Face(face)) = name else {
            return Ok((bounds, None));
        };
        let Ok(plane) = self.face_plane(shape, face) else {
            return Ok((bounds, None));
        };
        let mut flat = bounds;
        if let Some(axis) = (0..3).find(|i| (plane.normal[*i].abs() - 1.0).abs() < 1e-9) {
            flat.min[axis] = plane.origin[axis];
            flat.max[axis] = plane.origin[axis];
        }
        Ok((flat, Some(plane)))
    }

    /// The cut's result with the faces of `split_faces` split in two.
    fn split_named_faces(&self, shape: &mut MockShape, target: &MockShape, tool: &MockShape) {
        let split = self.split_faces.borrow();
        if split.is_empty() {
            return;
        }
        let centre =
            |b: &BoundingBox| -> [f64; 3] { std::array::from_fn(|i| (b.min[i] + b.max[i]) / 2.0) };
        let (Some(target_box), Some(tool_box), Some(bounds)) =
            (target.bounds, tool.bounds, shape.bounds)
        else {
            return;
        };
        let (c, t) = (centre(&target_box), centre(&tool_box));
        let mut points = [t, std::array::from_fn(|i| 2.0 * c[i] - t[i])];
        points.sort_by(|a, b| {
            a.iter()
                .zip(b)
                .map(|(x, y)| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal))
                .find(|o| o.is_ne())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let faces: Vec<FaceName> = shape
            .faces
            .iter()
            .filter(|f| split.contains(&f.to_string()))
            .cloned()
            .collect();
        for face in faces {
            let pieces = [face.clone().piece(0), face.clone().piece(1)];
            shape.faces.retain(|f| *f != face);
            shape.faces.extend(pieces.iter().cloned());
            let mut edges = Vec::new();
            for (a, b) in std::mem::take(&mut shape.edges) {
                if a == face || b == face {
                    for piece in &pieces {
                        let other = if a == face { b.clone() } else { a.clone() };
                        edges.push((piece.clone(), other));
                    }
                } else {
                    edges.push((a, b));
                }
            }
            shape.edges = edges;
            for (piece, point) in pieces.iter().zip(points) {
                self.piece_points
                    .borrow_mut()
                    .push((bounds, piece.to_string(), point));
            }
        }
    }

    /// A modelled thread's pieces on `face` ([`Self::thread_pieces`]):
    /// four a turn over the part `span` along the face (from its low end),
    /// named from the nearer end, numbered along the thread as other names,
    /// each meeting the next, the end pieces the face where the part ends
    /// inside it and the end chamfers' cones `chamfered` (low, high).
    #[allow(clippy::too_many_arguments)]
    fn thread_pieces_on(
        &self,
        shape: &mut MockShape,
        named: &dyn Fn(&str) -> FaceName,
        face: &FaceName,
        span: (f64, f64),
        length: f64,
        pitch: f64,
        chamfered: (bool, bool),
    ) {
        let (from, to) = span;
        let turns = ((to - from) / pitch - 1e-9).ceil().max(1.0) as u32;
        let count = 4 * turns;
        let piece = |role: &str, k: u32| {
            let mut name = named(role);
            name.split = vec![k];
            name
        };
        let pieces: Vec<FaceName> = (0..count)
            .map(|k| {
                let high = count - 1 - k;
                if k <= high {
                    piece("low_thread", k)
                } else {
                    piece("high_thread", high)
                }
            })
            .collect();
        let mut aliases = self
            .face_aliases
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for (k, name) in (0u32..).zip(&pieces) {
            aliases.insert(
                name.to_string(),
                vec![piece("thread", count + k).to_string()],
            );
        }
        drop(aliases);
        shape.faces.extend(pieces.iter().cloned());
        for pair in pieces.windows(2) {
            shape.edges.push((pair[0].clone(), pair[1].clone()));
        }
        let (first, last) = (pieces[0].clone(), pieces[pieces.len() - 1].clone());
        if from > 1e-9 {
            shape.edges.push((face.clone(), first.clone()));
        } else if chamfered.0 {
            shape.edges.push((named("thread_chamfer_low"), first));
        }
        if to < length - 1e-9 {
            shape.edges.push((face.clone(), last));
        } else if chamfered.1 {
            shape.edges.push((named("thread_chamfer_high"), last));
        }
    }

    /// The other names of a face ([`Self::face_aliases`]).
    fn aliases_of(&self, face: &FaceName) -> Vec<FaceName> {
        self.face_aliases
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&face.to_string())
            .map(|names| names.iter().filter_map(|n| n.parse().ok()).collect())
            .unwrap_or_default()
    }

    /// The names a face is listed with: its own, then the others
    /// ([`Self::face_aliases`]); none for one of [`Self::unnamed_faces`].
    fn listed_names(&self, face: &FaceName) -> Vec<String> {
        let name = face.to_string();
        if self.unnamed_faces.borrow().contains(&name) {
            return Vec::new();
        }
        std::iter::once(name)
            .chain(self.aliases_of(face).iter().map(ToString::to_string))
            .collect()
    }

    /// Counts a read of a shape's faces in [`Self::face_reads`]; an error
    /// for one named in [`Self::fail`].
    fn face_read(&self, read: &'static str) -> Result<(), KernelError> {
        *self
            .face_reads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(read)
            .or_default() += 1;
        if self.fail.borrow().contains(read) {
            return Err(KernelError::failed(format!("{read} failed")));
        }
        Ok(())
    }

    /// The face of the shape that `reference` finds by another name.
    fn aliased(&self, shape: &MockShape, reference: &FaceName) -> Option<FaceName> {
        shape
            .faces
            .iter()
            .find(|f| self.aliases_of(f).iter().any(|a| a.matches(reference)))
            .cloned()
    }

    /// `edge` with each face that the shape has only by another name in
    /// the face's own name.
    fn unaliased(&self, shape: &MockShape, edge: &EdgeName) -> EdgeName {
        let own = |f: &FaceName| {
            if shape.has_face(f) {
                f.clone()
            } else {
                self.aliased(shape, f).unwrap_or_else(|| f.clone())
            }
        };
        let [a, b] = edge.faces();
        let mut found = EdgeName::new(own(a), own(b));
        found.index = edge.index;
        found
    }

    /// Gives the faces of `shape` that [`MockKernel::renamed_faces`] lists
    /// their names in place (mitcad#4547): each new name meets every face
    /// the old one met.
    fn rename_faces(&self, shape: &mut MockShape) {
        let renamed = self.renamed_faces.borrow();
        if renamed.is_empty() {
            return;
        }
        let names_of = |face: &FaceName| -> Vec<FaceName> {
            match renamed.get(&face.to_string()) {
                Some(names) => names
                    .iter()
                    .map(|n| n.parse().expect("a face name"))
                    .collect(),
                None => vec![face.clone()],
            }
        };
        shape.faces = shape.faces.iter().flat_map(names_of).collect();
        shape.edges = shape
            .edges
            .iter()
            .flat_map(|(a, b)| {
                let others = names_of(b);
                names_of(a)
                    .into_iter()
                    .flat_map(move |a| others.clone().into_iter().map(move |b| (a.clone(), b)))
                    .collect::<Vec<_>>()
            })
            .collect();
    }

    fn dress(
        &self,
        op: &'static str,
        role: fn(FeatureUid, EdgeName) -> FaceName,
        feature: FeatureUid,
        body: &MockShape,
        edges: &[EdgeName],
        size: String,
    ) -> Result<MockShape, KernelError> {
        self.call(op)?;
        let mut shape = MockShape {
            history: format!("{op}({},{size})", body.history),
            ..body.clone()
        };
        for edge in edges {
            let mut matched: Vec<_> = body.matching_edges(edge).into_iter().cloned().collect();
            if matched.is_empty() {
                let own = self.unaliased(body, edge);
                matched = body.matching_edges(&own).into_iter().cloned().collect();
            }
            if matched.is_empty() {
                return Err(KernelError::failed(format!("the body has no edge {edge}")));
            }
            for (a, b) in matched {
                let face = role(feature, EdgeName::new(a.clone(), b.clone()));
                // The new face meets both faces of the edge and the faces at
                // its ends (those next to both).
                let next_to = |x: &FaceName| -> Vec<FaceName> {
                    body.edges
                        .iter()
                        .filter_map(|(p, q)| {
                            if p == x {
                                Some(q.clone())
                            } else if q == x {
                                Some(p.clone())
                            } else {
                                None
                            }
                        })
                        .collect()
                };
                let ends: Vec<FaceName> = next_to(&a)
                    .into_iter()
                    .filter(|f| next_to(&b).contains(f) && *f != a && *f != b)
                    .collect();
                shape.edges.retain(|e| *e != (a.clone(), b.clone()));
                for neighbour in [a, b].into_iter().chain(ends) {
                    shape.edges.push((face.clone(), neighbour));
                }
                shape.faces.push(face);
            }
        }
        Ok(shape)
    }
}

fn number(value: f64) -> String {
    format!("{value}")
}

/// A closed polygon cut to the rectangle from `low` to `high` (the
/// Sutherland-Hodgman clip, one side of the rectangle after another): a
/// local section's face on a box in the mock's views (mitcad#3519).
fn clipped_to_box(polygon: &[[f64; 2]], low: [f64; 2], high: [f64; 2]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = polygon.to_vec();
    for (k, bound, keep_above) in [
        (0, low[0], true),
        (0, high[0], false),
        (1, low[1], true),
        (1, high[1], false),
    ] {
        let inside = |p: [f64; 2]| {
            if keep_above {
                p[k] >= bound
            } else {
                p[k] <= bound
            }
        };
        let input = std::mem::take(&mut out);
        let n = input.len();
        for i in 0..n {
            let (a, b) = (input[i], input[(i + 1) % n]);
            if inside(a) {
                out.push(a);
            }
            if inside(a) != inside(b) {
                let t = (bound - a[k]) / (b[k] - a[k]);
                out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            }
        }
    }
    out
}

/// Where the plane through `origin` square to `normal` cuts the box from
/// `low` to `high`, as a polygon in turn round it (ordered as `seen` maps
/// its points into a view looking along the normal), cut to the stretch
/// from `from` to `to` along `along` measured from `start` (either end
/// infinite for an open one): a leg's cut face of a box in the mock's
/// cross-sections along an offset line (mitcad#4013). Empty when the plane
/// misses the box or the stretch the cut.
#[allow(clippy::too_many_arguments)]
fn box_cut_in_stretch(
    low: [f64; 3],
    high: [f64; 3],
    origin: [f64; 3],
    normal: [f64; 3],
    start: [f64; 3],
    along: [f64; 3],
    [from, to]: [f64; 2],
    seen: impl Fn([f64; 3]) -> [f64; 2],
) -> Vec<[f64; 3]> {
    let dot =
        |a: [f64; 3], b: [f64; 3], c: [f64; 3]| (0..3).map(|k| (a[k] - b[k]) * c[k]).sum::<f64>();
    let corner = |i: usize| {
        [
            if i & 1 == 0 { low[0] } else { high[0] },
            if i & 2 == 0 { low[1] } else { high[1] },
            if i & 4 == 0 { low[2] } else { high[2] },
        ]
    };
    let mut points: Vec<[f64; 3]> = Vec::new();
    for i in 0..8 {
        for bit in [1, 2, 4] {
            if i & bit != 0 {
                continue;
            }
            let (p, q) = (corner(i), corner(i | bit));
            let (sp, sq) = (dot(p, origin, normal), dot(q, origin, normal));
            if (sp > 1e-9) == (sq > 1e-9) {
                continue;
            }
            let t = sp / (sp - sq);
            let x: [f64; 3] = std::array::from_fn(|k| p[k] + (q[k] - p[k]) * t);
            if !points
                .iter()
                .any(|y| (0..3).all(|k| (x[k] - y[k]).abs() < 1e-9))
            {
                points.push(x);
            }
        }
    }
    if points.len() < 3 {
        return Vec::new();
    }
    let n = points.len() as f64;
    let flat: Vec<[f64; 2]> = points.iter().map(|p| seen(*p)).collect();
    let c = [
        flat.iter().map(|p| p[0]).sum::<f64>() / n,
        flat.iter().map(|p| p[1]).sum::<f64>() / n,
    ];
    let mut order: Vec<usize> = (0..points.len()).collect();
    order.sort_by(|a, b| {
        let angle = |i: usize| (flat[i][1] - c[1]).atan2(flat[i][0] - c[0]);
        angle(*a).total_cmp(&angle(*b))
    });
    let mut polygon: Vec<[f64; 3]> = order.into_iter().map(|i| points[i]).collect();
    // One end of the stretch after the other (Sutherland-Hodgman).
    for side in [1.0, -1.0] {
        let bound = if side > 0.0 { from } else { to };
        if !bound.is_finite() {
            continue;
        }
        let inside = |p: [f64; 3]| side * (dot(p, start, along) - bound) >= 0.0;
        let input = std::mem::take(&mut polygon);
        let m = input.len();
        for i in 0..m {
            let (a, b) = (input[i], input[(i + 1) % m]);
            if inside(a) {
                polygon.push(a);
            }
            if inside(a) != inside(b) {
                let (sa, sb) = (dot(a, start, along) - bound, dot(b, start, along) - bound);
                let t = sa / (sa - sb);
                polygon.push(std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t));
            }
        }
    }
    if polygon.len() < 3 {
        return Vec::new();
    }
    polygon
}

/// ` taper <t>` for an emboss's tapered walls (mitcad#1547), empty for 0.
fn taper_text(taper: f64) -> String {
    if taper == 0.0 {
        String::new()
    } else {
        format!(" taper {}", number(taper))
    }
}

/// The body's faces the references match.
fn faces_matching(body: &MockShape, references: &[FaceName]) -> Vec<FaceName> {
    body.faces
        .iter()
        .filter(|f| references.iter().any(|r| f.matches(r)))
        .cloned()
        .collect()
}

/// The edges of fillet or chamfer sets: the named ones and those of the faces.
fn set_edges<'a>(
    body: &MockShape,
    sets: impl Iterator<Item = (&'a [EdgeName], &'a [FaceName])>,
) -> Vec<EdgeName> {
    let mut edges = Vec::new();
    for (named, faces) in sets {
        edges.extend(named.iter().cloned());
        for (a, b) in &body.edges {
            if faces.iter().any(|f| a.matches(f) || b.matches(f)) {
                edges.push(EdgeName::new(a.clone(), b.clone()));
            }
        }
    }
    edges
}

/// The answer set for `asked` in `edges_before_merge` or `faces_before_merge`.
fn before_merge_of<T: std::str::FromStr>(
    answers: &BTreeMap<String, (String, usize, usize)>,
    asked: &str,
) -> Option<mitcad_model_base::kernel::BeforeMerge<T>> {
    let (name, part, parts) = answers.get(asked)?;
    Some(mitcad_model_base::kernel::BeforeMerge {
        name: name.parse().ok()?,
        part: *part,
        parts: *parts,
        merge: 0,
    })
}

impl Kernel for MockKernel {
    type Shape = MockShape;
    type Instances = mitcad_model_base::instances::Here;

    fn sheet_trim_domain(
        &self,
        spec: &mitcad_model_base::sheet_charts::SheetTrimSpec<'_>,
    ) -> Result<mitcad_model_base::sheet_charts::SheetTrimResult, KernelError> {
        if !self.bent_sheets {
            return Err(KernelError::Unsupported("sheet domain trimming"));
        }
        self.call("sheet_trim_domain")?;
        bent_sheets::untouched(spec)
    }

    fn sheet_shape(
        &self,
        spec: &mitcad_model_base::sheet_charts::SheetShapeSpec<'_>,
        _prefix: &str,
    ) -> Result<mitcad_model_base::sheet_charts::SheetGeometry<MockShape>, KernelError> {
        self.offered("sheet_shape", "sheet shape construction")?;
        self.call("sheet_shape")?;
        if self.bent_sheets && bent_sheets::bent(spec) {
            return bent_sheets::solid(spec);
        }
        let mut solids = Vec::new();
        for patch in spec.patches {
            let mitcad_model_base::sheet_charts::SheetEmbedding::Plane {
                front_frame: frame,
                front_to_back_sign,
            } = &patch.embedding
            else {
                return Err(KernelError::Unsupported("mock cylindrical sheet"));
            };
            let start = 0.0;
            let mut points = Vec::new();
            for segment in patch
                .regions
                .iter()
                .flat_map(|r| &r.loops)
                .flat_map(|l| &l.edges)
            {
                let key = match &segment.piece.curve {
                    mitcad_model_base::sheet_charts::SheetCurveId::Sketch { segment, .. } => {
                        segment.clone()
                    }
                    mitcad_model_base::sheet_charts::SheetCurveId::Generated { .. } => {
                        "c1".parse().expect("segment")
                    }
                };
                let region = mitcad_model_base::profile::ProfileRegion {
                    key: "r{c1}".parse().expect("region"),
                    loops: vec![mitcad_model_base::profile::ProfileLoop {
                        segments: vec![mitcad_model_base::profile::ProfileSegment {
                            key,
                            geometry: segment.curve.geometry.clone(),
                        }],
                    }],
                };
                let (min, max) = region.bounds();
                for x in [min[0], max[0]] {
                    for y in [min[1], max[1]] {
                        for z in [start, start + spec.thickness] {
                            let p = frame.point([x, y]);
                            points.push(std::array::from_fn(|i| {
                                p[i] + z * front_to_back_sign.sign() * frame.normal()[i]
                            }));
                        }
                    }
                }
            }
            solids.push(mitcad_model_base::sheet_charts::SheetSolid {
                membership: (0..patch.regions.len())
                    .map(|region| mitcad_model_base::sheet_charts::RegionMembership {
                        domain: patch.domain,
                        region,
                    })
                    .collect(),
                shape: MockShape {
                    history: format!(
                        "sheet({:?}:{:?}:{start}..{})",
                        patch.domain,
                        frame,
                        start + spec.thickness
                    ),
                    faces: ["sheet_front", "sheet_back"]
                        .iter()
                        .map(|role| {
                            format!("{}:{role}({})", patch.domain.feature(), patch.domain.slot())
                                .parse()
                                .expect("sheet face name")
                        })
                        .collect(),
                    edges: Vec::new(),
                    parts: Vec::new(),
                    prisms: Vec::new(),
                    bounds: Some(BoundingBox {
                        min: std::array::from_fn(|i| {
                            points
                                .iter()
                                .map(|p: &[f64; 3]| p[i])
                                .fold(f64::INFINITY, f64::min)
                        }),
                        max: std::array::from_fn(|i| {
                            points
                                .iter()
                                .map(|p| p[i])
                                .fold(f64::NEG_INFINITY, f64::max)
                        }),
                    }),
                },
            });
        }
        Ok(mitcad_model_base::sheet_charts::SheetGeometry {
            solids,
            diagnostics: Vec::new(),
        })
    }

    fn extrude(&self, spec: &ExtrudeSpec<'_>) -> Result<MockShape, KernelError> {
        self.call("extrude")?;
        if self
            .extrude_fail_starts
            .borrow()
            .iter()
            .any(|s| (s - spec.start).abs() < 1e-9)
        {
            return Err(KernelError::failed("the profile produced an invalid shape"));
        }
        let feature = spec.feature;
        self.extrusion_begins(feature);
        self.extrusion_directions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(feature, spec.direction);
        if self.prism_profiles.get()
            && let Some(prism) = MockPrism::of(spec)
        {
            self.prisms
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(feature, prism);
        }
        let mut parts = Vec::new();
        for region in spec.regions {
            let start = FaceName::start(feature, region.key.clone());
            let end = FaceName::end(feature, region.key.clone());
            let mut faces = vec![start.clone(), end.clone()];
            let mut edges = Vec::new();
            for profile_loop in &region.loops {
                let sides: Vec<FaceName> = profile_loop
                    .segments
                    .iter()
                    .map(|s| FaceName::side(feature, s.key.clone()))
                    .collect();
                for (i, side) in sides.iter().enumerate() {
                    // Neighbours around the loop; a loop of one closed curve has a seam.
                    edges.push((side.clone(), sides[(i + 1) % sides.len()].clone()));
                    edges.push((side.clone(), start.clone()));
                    edges.push((side.clone(), end.clone()));
                }
                faces.extend(sides);
            }
            let (min, max) = region.bounds();
            if self.measures_selections.get() || self.extruded_boxes.get() {
                self.keep_side_planes(
                    spec,
                    region,
                    [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0],
                );
            }
            // Profiles are in sketch coordinates; both their frame and
            // the sweep direction are in the body's component space.
            let mut corners: Vec<[f64; 3]> = Vec::with_capacity(8);
            for u in [min[0], max[0]] {
                for v in [min[1], max[1]] {
                    let point = spec.frame.point([u, v]);
                    for offset in [spec.start, spec.end] {
                        corners.push(std::array::from_fn(|i| {
                            point[i] + offset * spec.direction[i]
                        }));
                    }
                }
            }
            parts.push(MockShape {
                history: format!(
                    "prism({feature}:{}..{})",
                    number(spec.start),
                    number(spec.end)
                ),
                faces,
                edges,
                bounds: Some(BoundingBox {
                    min: std::array::from_fn(|i| {
                        corners.iter().map(|c| c[i]).fold(f64::INFINITY, f64::min)
                    }),
                    max: std::array::from_fn(|i| {
                        corners
                            .iter()
                            .map(|c| c[i])
                            .fold(f64::NEG_INFINITY, f64::max)
                    }),
                }),
                parts: Vec::new(),
                prisms: Vec::new(),
            });
        }
        self.extrusion_ends(feature);
        // Faces named otherwise (mitcad#4547).
        for part in &mut parts {
            self.rename_faces(part);
        }
        let prisms = self.prisms_of(spec);
        if self.fuses_regions.get() {
            parts = fused_regions(parts);
        }
        if parts.len() == 1 {
            return Ok(MockShape {
                prisms,
                ..parts.remove(0)
            });
        }
        let all: Vec<&MockShape> = parts.iter().collect();
        let mut shape = MockShape::merged(
            format!(
                "prism({feature}:{}..{})",
                number(spec.start),
                number(spec.end)
            ),
            &all,
            &[],
        );
        shape.parts = parts;
        shape.prisms = prisms;
        Ok(shape)
    }

    fn solids(&self, shape: &MockShape) -> Result<Vec<MockShape>, KernelError> {
        if self.sheets_hold_no_solids.get() && matches!(self.body_kind(shape), Ok(BodyKind::Sheet))
        {
            return Ok(Vec::new());
        }
        Ok(if shape.parts.is_empty() {
            vec![shape.clone()]
        } else {
            let solid = |part: &MockShape| MockShape {
                prisms: shape.prisms.clone(),
                ..part.clone()
            };
            shape.parts.iter().map(solid).collect()
        })
    }

    fn boolean(
        &self,
        op: BooleanOp,
        targets: &[&MockShape],
        tool: &MockShape,
    ) -> Result<BooleanOutput<MockShape>, KernelError> {
        let name = match op {
            BooleanOp::Join => "join",
            BooleanOp::Cut => "cut",
            BooleanOp::Intersect => "intersect",
        };
        self.call(name)?;
        if targets
            .iter()
            .any(|shape| self.boolean_fail_targets.borrow().contains(&shape.history))
        {
            return Err(KernelError::failed("target Boolean failed"));
        }
        if self.boolean_fail_tools.borrow().contains(&tool.history) {
            return Err(KernelError::failed("tool Boolean failed"));
        }
        if op == BooleanOp::Intersect && self.intersect_empty_tools.borrow().contains(&tool.history)
        {
            return Ok(BooleanOutput {
                pieces: Vec::new(),
                touched: vec![false; targets.len()],
            });
        }
        let mut touched = self
            .touch
            .borrow()
            .clone()
            .unwrap_or_else(|| vec![true; targets.len()]);
        // Intersections by the bounds (mitcad#1534): which targets lie
        // within the tool's bounds, and which miss them.
        let by_bounds = op == BooleanOp::Intersect && self.intersects_by_bounds.get();
        let within_tool = |target: &MockShape| match (target.bounds, tool.bounds) {
            (Some(t), Some(b)) => {
                (0..3).all(|k| t.min[k] >= b.min[k] - 1e-9 && t.max[k] <= b.max[k] + 1e-9)
            }
            _ => false,
        };
        if by_bounds
            || (op == BooleanOp::Cut && self.cuts_by_bounds.get())
            || (op == BooleanOp::Join && self.joins_by_bounds.get())
        {
            for (i, target) in targets.iter().enumerate() {
                if let (Some(t), Some(b)) = (target.bounds, tool.bounds)
                    && !t.overlaps(&b, -1e-9)
                {
                    touched[i] = false;
                }
            }
        }
        let lost = self.lose.borrow().clone();
        // With `half_space_cuts` too, a half-space cuts by its plane
        // (mitcad#7286), below.
        let plane_cut = op == BooleanOp::Cut
            && self.half_space_cuts.get()
            && self.box_planes.borrow().contains_key(&tool.history);
        if op != BooleanOp::Join && self.box_booleans.get() && !plane_cut {
            let output = if self.box_rooms.get() {
                self.boolean_with_rooms(op, targets, tool, &lost)
            } else {
                box_boolean(op, targets, tool, &lost)
            };
            return Ok(prisms::carried(output, targets, tool));
        }
        let mut pieces = Vec::new();
        if op == BooleanOp::Join {
            let sources: Vec<usize> = (0..targets.len()).filter(|i| touched[*i]).collect();
            if !sources.is_empty() {
                let reached = self.join_parts.borrow().clone();
                let mut inputs: Vec<&MockShape> = Vec::new();
                for i in &sources {
                    let target = targets[*i];
                    match &reached {
                        Some(reached) if !target.parts.is_empty() => {
                            for (k, part) in target.parts.iter().enumerate() {
                                if reached.get(k).copied().unwrap_or(true) {
                                    inputs.push(part);
                                } else {
                                    pieces.push(BooleanPiece {
                                        shape: part.clone(),
                                        sources: vec![*i],
                                    });
                                }
                            }
                        }
                        _ => inputs.push(target),
                    }
                }
                inputs.push(tool);
                let history = format!(
                    "join({})",
                    inputs
                        .iter()
                        .map(|s| s.history.as_str())
                        .collect::<Vec<_>>()
                        .join(",")
                );
                pieces.push(BooleanPiece {
                    shape: MockShape::merged(history, &inputs, &lost),
                    sources,
                });
            }
        } else {
            let verb = if op == BooleanOp::Cut {
                "cut"
            } else {
                "common"
            };
            let boxes = self.piece_boxes.borrow().clone();
            for (i, target) in targets.iter().enumerate() {
                if !touched[i] {
                    continue;
                }
                if op == BooleanOp::Intersect && (self.is_surface(target) || self.is_surface(tool))
                {
                    continue;
                }
                if by_bounds && within_tool(target) {
                    let mut shape = (*target).clone();
                    shape.history = format!("common({},{})", target.history, tool.history);
                    pieces.push(BooleanPiece {
                        shape,
                        sources: vec![i],
                    });
                    continue;
                }
                if let Some(boxes) = &boxes {
                    for (k, bounds) in boxes.iter().enumerate() {
                        let history = format!("{verb}({},{})#{k}", target.history, tool.history);
                        let mut shape = MockShape::merged(history, &[target, tool], &lost);
                        shape.bounds = Some(*bounds);
                        pieces.push(BooleanPiece {
                            shape,
                            sources: vec![i],
                        });
                    }
                    continue;
                }
                let count = self.split.get().unwrap_or(1);
                let half_space = if op == BooleanOp::Cut && self.half_space_cuts.get() {
                    self.box_planes.borrow().get(&tool.history).copied()
                } else {
                    None
                };
                for k in 0..count {
                    let mut history = format!("{verb}({},{})", target.history, tool.history);
                    if count > 1 {
                        history.push_str(&format!("#{k}"));
                    }
                    let mut shape = MockShape::merged(history, &[target, tool], &lost);
                    if let Some((point, normal)) = half_space {
                        shape.bounds = target.bounds.and_then(|b| clipped(&b, point, normal));
                    }
                    if op == BooleanOp::Cut && self.cuts_keep_bounds.get() {
                        shape.bounds = target.bounds;
                    }
                    if op == BooleanOp::Cut {
                        self.split_named_faces(&mut shape, target, tool);
                        for (a, b) in self.cut_edges.borrow().iter() {
                            let edge = (a.clone(), b.clone());
                            if shape.has_face(a)
                                && shape.has_face(b)
                                && !shape.edges.contains(&edge)
                            {
                                shape.edges.push(edge);
                            }
                        }
                    }
                    pieces.push(BooleanPiece {
                        shape,
                        sources: vec![i],
                    });
                }
            }
        }
        if self.empty_results.borrow().contains(name) {
            for piece in &mut pieces {
                piece.shape = emptied(&piece.shape);
            }
        }
        let mut output = BooleanOutput { pieces, touched };
        if op == BooleanOp::Join {
            self.mark_join(&mut output, targets);
        }
        Ok(prisms::carried(output, targets, tool))
    }

    fn fillet(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        sets: &[FilletSet<'_>],
        rolling_ball_corners: bool,
    ) -> Result<MockShape, KernelError> {
        self.hook("fillet");
        if let Some(log) = &self.fillets {
            log.begin(sets);
        }
        let sizes: Vec<String> = sets
            .iter()
            .map(|set| {
                let size = match set.size {
                    FilletSize::Constant { radius } => number(radius),
                    size => format!("{size:?}"),
                };
                // (Which edges of the set's faces, mitcad#8064.)
                let size = match set.topology {
                    mitcad_model_base::kernel::FaceTopology::Both => size,
                    topology => format!("{size},{topology:?} edges"),
                };
                if set.curvature {
                    let section = if set.two_span { " two-span" } else { "" };
                    format!("{size},G2 weight {}{section}", number(set.weight))
                } else if set.weight > 0.0 && set.weight != 1.0 {
                    // A tangent set's weighted conic (mitcad#4862); a weight
                    // of 0 or less is not given, the rolling ball, as in the
                    // geometry.
                    format!("{size},weight {}", number(set.weight))
                } else {
                    size
                }
            })
            .collect();
        let corners = if rolling_ball_corners { "" } else { ",setback" };
        let edges = set_edges(body, sets.iter().map(|s| (s.edges, s.faces)));
        let shape = self.dress(
            "fillet",
            FaceName::fillet,
            feature,
            body,
            &edges,
            format!("{}{corners}", sizes.join(";")),
        )?;
        Ok(self.marked_fillet(body, shape))
    }

    fn chamfer(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        sets: &[Chamfer<'_>],
        corner: ChamferCorner,
    ) -> Result<MockShape, KernelError> {
        self.offered("chamfer", "chamfer")?;
        let sizes: Vec<String> = sets
            .iter()
            .map(|set| {
                format!(
                    "{:?}{}{}",
                    set.size,
                    set.reference.map_or(String::new(), |f| format!(",on {f}")),
                    if set.flip { ",flip" } else { "" }
                )
            })
            .collect();
        let edges = set_edges(body, sets.iter().map(|s| (s.edges, s.faces)));
        let corner = match corner {
            ChamferCorner::Chamfer => String::new(),
            other => format!(",{other:?} corners"),
        };
        self.dress(
            "chamfer",
            FaceName::chamfer,
            feature,
            body,
            &edges,
            format!("{}{corner}", sizes.join(";")),
        )
    }

    // Face operations (F2): the history records the operation; new faces
    // get the names the OCCT kernel gives them.

    fn shell(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        spec: &ShellSpec<'_>,
    ) -> Result<MockShape, KernelError> {
        self.offered("shell", "shell")?;
        self.call("shell")?;
        // Faces with their own thickness (mitcad#2443), when there are any:
        // `,own=<face>:<inside>/<outside>;…`.
        let own = if spec.own.is_empty() {
            String::new()
        } else {
            let faces: Vec<String> = spec
                .own
                .iter()
                .map(|own| {
                    format!(
                        "{}:{}/{}",
                        own.face,
                        number(own.inside),
                        number(own.outside)
                    )
                })
                .collect();
            format!(",own={}", faces.join(";"))
        };
        let mut shape = MockShape::merged(
            format!(
                "shell({},{},{}{own})",
                body.history,
                number(spec.inside),
                number(spec.outside)
            ),
            &[body],
            &faces_matching(body, spec.faces),
        );
        // The inside of the wall along each kept face, and the end of the
        // wall where each removed face was.
        for face in &body.faces {
            let role = if spec.faces.iter().any(|r| face.matches(r)) {
                "offset_cap"
            } else {
                "offset"
            };
            shape.faces.push(FaceName::new(
                feature,
                role,
                Some(RoleKey::Face(Box::new(face.clone()))),
            ));
        }
        Ok(shape)
    }

    fn draft(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        spec: &DraftSpec<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        self.offered("draft", "draft")?;
        self.call("draft")?;
        let point = |p: [f64; 3]| {
            let p: Vec<String> = p.iter().map(|v| number(round(*v))).collect();
            format!("({})", p.join(", "))
        };
        let plane = match &spec.plane {
            ToolInput::Plane { origin, normal } => format!("{} {}", point(*origin), point(*normal)),
            ToolInput::Face { face, .. } => format!("face {face}"),
            _ => "another tool".to_owned(),
        };
        let faces: Vec<String> = spec.faces.iter().map(ToString::to_string).collect();
        // A pull direction of its own (mitcad#4619) only where there is one.
        let pull = spec
            .pull
            .map_or_else(String::new, |p| format!(", pull {}", point(p)));
        self.drafts.borrow_mut().push(format!(
            "{feature}: {} about {plane}{pull}{}{}",
            faces.join(" "),
            if spec.flip { ", flip" } else { "" },
            // Move Parting Line (mitcad#5972) only where it is on.
            if spec.move_parting_line {
                ", move parting line"
            } else {
                ""
            }
        ));
        // Fixed edges (mitcad#2834) are marked only where there are any.
        let mut fixed = if spec.fixed_edges.is_empty() {
            String::new()
        } else {
            format!(",fixed {}", spec.fixed_edges.len())
        };
        // A parting line (mitcad#4618) likewise, and its other side.
        if !spec.parting_edges.is_empty() {
            fixed.push_str(&format!(",parting {}", spec.parting_edges.len()));
            // Both sides (mitcad#4819): the other side's angle.
            if let Some(angle2) = spec.angle2 {
                fixed.push_str(&format!(",both sides {}", number(angle2)));
            }
        }
        if spec.other_side {
            fixed.push_str(",other_side");
        }
        // Move Parting Line (mitcad#5972), and the other side's angle it
        // takes about a plane.
        if spec.move_parting_line {
            fixed.push_str(",move parting line");
            if let Some(angle2) = spec.angle2 {
                fixed.push_str(&format!(" both sides {}", number(angle2)));
            }
        }
        Ok(MockShape {
            history: format!("draft({},{}{fixed})", body.history, number(spec.angle)),
            ..body.clone()
        })
    }

    fn offset_faces(
        &self,
        _feature: FeatureUid,
        body: &MockShape,
        _faces: &[FaceName],
        distance: f64,
        tangent_chain: bool,
    ) -> Result<MockShape, KernelError> {
        self.offered("offset_faces", "offset faces")?;
        self.hook("offset_faces");
        if self.replays && !self.face_listing {
            return Err(KernelError::Unsupported("offset faces"));
        }
        self.call("offset_faces")?;
        // The tangent chain (mitcad#2438) is marked only where it is on.
        let chain = if tangent_chain { ",tangent_chain" } else { "" };
        Ok(MockShape {
            history: format!("offset({},{}{chain})", body.history, number(distance)),
            ..body.clone()
        })
    }

    // Offset face carrying its tangent chain (mitcad#4531): marked as such.
    fn offset_faces_carrying_tangent(
        &self,
        _feature: FeatureUid,
        body: &MockShape,
        _faces: &[FaceName],
        distance: f64,
    ) -> Result<MockShape, KernelError> {
        self.offered(
            "offset_faces_carrying_tangent",
            "offset faces carrying their tangent faces",
        )?;
        self.hook("offset_faces");
        if self.replays && !self.face_listing {
            return Err(KernelError::Unsupported("offset faces"));
        }
        self.call("offset_faces_carrying_tangent")?;
        Ok(MockShape {
            history: format!(
                "offset({},{},carry_tangent)",
                body.history,
                number(distance)
            ),
            ..body.clone()
        })
    }

    // Knurls (mitcad#4614): the spec recorded (`knurl <faces> <form> angle
    // <deg> teeth <counts> depth <mm> part <part>`), the body with a face
    // `<feature>:knurl(<face>)` for each face, the band of those faces.
    fn knurl(
        &self,
        body: &MockShape,
        spec: &mitcad_model_base::kernel::KnurlSpec<'_>,
    ) -> Result<mitcad_model_base::kernel::Knurled<MockShape>, KernelError> {
        self.offered("knurl", "knurls")?;
        self.call("knurl")?;
        for face in spec.faces {
            if !body.has_face(&face.face) {
                return Err(KernelError::failed(format!(
                    "the body has no face {}",
                    face.face
                )));
            }
        }
        let names = spec
            .faces
            .iter()
            .map(|f| f.face.to_string())
            .collect::<Vec<_>>()
            .join(",");
        self.specs.borrow_mut().push(format!(
            "knurl {names} {:?} angle {:.4} teeth {:?} depth {:?} part {:?}",
            spec.form,
            spec.angle.to_degrees(),
            spec.faces.iter().map(|f| f.teeth).collect::<Vec<_>>(),
            spec.faces
                .iter()
                .map(|f| format!("{:.4}", f.depth))
                .collect::<Vec<_>>(),
            spec.part
        ));
        let knurls: Vec<FaceName> = spec
            .faces
            .iter()
            .map(|f| {
                FaceName::new(
                    spec.feature,
                    "knurl",
                    Some(RoleKey::Face(Box::new(f.face.clone()))),
                )
            })
            .collect();
        let mut knurled = MockShape {
            history: format!("knurl({},{names})", body.history),
            ..body.clone()
        };
        knurled.faces.extend(knurls.iter().cloned());
        let band = MockShape {
            history: format!("knurl_band({names})"),
            faces: knurls,
            edges: Vec::new(),
            bounds: body.bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        };
        Ok(mitcad_model_base::kernel::Knurled {
            body: knurled,
            band,
        })
    }

    fn delete_faces(
        &self,
        _feature: FeatureUid,
        body: &MockShape,
        faces: &[FaceName],
    ) -> Result<MockShape, KernelError> {
        self.offered("delete_faces", "delete face")?;
        self.call("delete_faces")?;
        Ok(MockShape::merged(
            format!("delete({})", body.history),
            &[body],
            &faces_matching(body, faces),
        ))
    }

    /// With `replaces_faces` (mitcad#5763): the faces gone, one new face
    /// `<feature>:replace(<first face>)` in their place; those of
    /// `replace_loses` go with them.
    fn replace_faces(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        faces: &[FaceName],
        _target: &ToolInput<'_, MockShape>,
        tangent_chain: bool,
    ) -> Result<MockShape, KernelError> {
        self.offered("replace_faces", "replace face")?;
        if self.replays {
            return Ok(Self::replay_replaced(
                "replace",
                feature,
                body,
                faces,
                tangent_chain,
            ));
        }
        if !self.replaces_faces.get() {
            return Err(KernelError::Unsupported("replace face"));
        }
        self.call("replace_faces")?;
        let mut gone = faces_matching(body, faces);
        gone.extend(faces_matching(body, &self.replace_loses.borrow()));
        let Some(first) = faces.first() else {
            return Err(KernelError::failed("no faces to replace"));
        };
        let mut shape = MockShape::merged(format!("replace({})", body.history), &[body], &gone);
        shape.faces.push(FaceName::new(
            feature,
            "replace",
            Some(RoleKey::Face(Box::new(first.clone()))),
        ));
        Ok(shape)
    }

    fn split_body(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        tool: &ToolInput<'_, MockShape>,
        _extend: bool,
    ) -> Result<Vec<MockShape>, KernelError> {
        self.offered("split_body", "split body")?;
        self.call("split_body")?;
        let count = self.split.get().unwrap_or(2);
        // With `split_bounds` (`split_patch_bounds`): the axis and place
        // of a plane (a patch) square to it.
        let cut = match tool {
            ToolInput::Plane { origin, normal } if self.split_bounds.get() && count == 2 => (0..3)
                .find(|&i| (normal[i].abs() - 1.0).abs() < 1e-9)
                .map(|axis| (axis, origin[axis], normal[axis] > 0.0)),
            ToolInput::Face { shape, .. }
                if self.split_patch_bounds.get()
                    && count == 2
                    && shape.history.starts_with("patch(") =>
            {
                shape.bounds.and_then(|b| {
                    (0..3)
                        .find(|&i| (b.max[i] - b.min[i]).abs() < 1e-9)
                        .map(|axis| (axis, b.min[axis], false))
                })
            }
            _ => None,
        };
        // With `split_keys` (mitcad#5763): the cut face named after the
        // tool's face, as the geometry kernel names it.
        let key = match tool {
            ToolInput::Face { face, .. } if self.split_keys.get() => Some((*face).clone()),
            ToolInput::Body { shape } if self.split_keys.get() => shape.faces.first().cloned(),
            _ => None,
        }
        .map(|face| RoleKey::Face(Box::new(face)));
        Ok((0..count)
            .map(|k| {
                let mut piece = MockShape {
                    history: format!("split({})#{k}", body.history),
                    ..body.clone()
                };
                piece
                    .faces
                    .push(FaceName::new(feature, "split", key.clone()));
                if let (Some((axis, at, up)), Some(bounds)) = (cut, piece.bounds.as_mut()) {
                    // The first piece lies behind the plane along its normal.
                    if (k == 0) == up {
                        bounds.max[axis] = at;
                    } else {
                        bounds.min[axis] = at;
                    }
                }
                piece
            })
            .collect())
    }

    /// A surface body in two (mitcad#8127): with `split_bounds`, its bounds cut
    /// by a plane square to an axis, the piece behind the plane first; a plane
    /// beside the bounds divides nothing.
    fn split_sheet(
        &self,
        body: &MockShape,
        tool: &ToolInput<'_, MockShape>,
        _extend: bool,
    ) -> Result<Vec<MockShape>, KernelError> {
        self.offered("split_sheet", "splits of a surface body")?;
        self.call("split_sheet")?;
        let mut pieces: Vec<MockShape> = (0..2)
            .map(|k| MockShape {
                history: format!("split({})#{k}", body.history),
                ..body.clone()
            })
            .collect();
        if let ToolInput::Plane { origin, normal } = tool
            && self.split_bounds.get()
            && let Some(bounds) = body.bounds
            && let Some(axis) = (0..3).find(|&i| (normal[i].abs() - 1.0).abs() < 1e-9)
        {
            let at = origin[axis];
            if at <= bounds.min[axis] || at >= bounds.max[axis] {
                return Err(KernelError::failed(
                    "the splitting tool does not divide the body",
                ));
            }
            let (low, high) = if normal[axis] > 0.0 { (0, 1) } else { (1, 0) };
            pieces[low].bounds = Some(BoundingBox {
                max: std::array::from_fn(|i| if i == axis { at } else { bounds.max[i] }),
                ..bounds
            });
            pieces[high].bounds = Some(BoundingBox {
                min: std::array::from_fn(|i| if i == axis { at } else { bounds.min[i] }),
                ..bounds
            });
        }
        Ok(pieces)
    }

    fn split_faces(
        &self,
        _feature: FeatureUid,
        body: &MockShape,
        faces: &[FaceName],
        _tool: &ToolInput<'_, MockShape>,
        _extend: bool,
    ) -> Result<MockShape, KernelError> {
        self.offered("split_faces", "split face")?;
        self.call("split_faces")?;
        let mut shape = MockShape {
            history: format!("split_faces({})", body.history),
            ..body.clone()
        };
        for face in faces_matching(body, faces) {
            shape.faces.retain(|f| *f != face);
            shape.faces.push(face.clone().piece(0));
            shape.faces.push(face.piece(1));
        }
        Ok(shape)
    }

    fn count_edges(&self, shape: &MockShape, edge: &EdgeName) -> usize {
        let mut count = shape.matching_edges(edge).len();
        if count == 0 {
            count = shape.matching_edges(&self.unaliased(shape, edge)).len();
        }
        match edge.index {
            Some(k) => usize::from(k < count as u32),
            None => count,
        }
    }

    fn count_faces(&self, shape: &MockShape, face: &FaceName) -> Result<usize, KernelError> {
        self.offered("count_faces", "face lookup")?;
        Ok(usize::from(
            shape.has_face(face) || self.aliased(shape, face).is_some(),
        ))
    }

    /// Planes unless `surfaces` names another surface; areas by
    /// `face_areas` (0 otherwise).
    fn faces(
        &self,
        shape: &MockShape,
    ) -> Result<Vec<mitcad_model_base::kernel::FaceInfo>, KernelError> {
        self.offered("faces", "face listing")?;
        self.face_read("faces")?;
        if self.replays {
            if !self.face_listing {
                return Err(KernelError::Unsupported("face listing"));
            }
            return Ok(self.replay_faces(shape));
        }
        let surfaces = self.surfaces.borrow();
        let listed = self.listed_surfaces.borrow();
        let areas = self.face_areas.borrow();
        Ok(shape
            .faces
            .iter()
            .map(|face| {
                let name = face.to_string();
                mitcad_model_base::kernel::FaceInfo {
                    surface: listed.get(&name).cloned().unwrap_or_else(|| {
                        surfaces
                            .get(&name)
                            .map_or("plane", SurfaceGeometry::kind)
                            .to_owned()
                    }),
                    area: areas.get(&name).copied().unwrap_or(0.0),
                    names: self.listed_names(face),
                }
            })
            .collect())
    }

    /// With `names_faces`, the names `faces` lists.
    fn face_name_lists(&self, shape: &MockShape) -> Result<Vec<Vec<String>>, KernelError> {
        self.offered("face_name_lists", "face names alone")?;
        if !self.names_faces.get() {
            return Err(KernelError::Unsupported("face names alone"));
        }
        self.face_read("face_name_lists")?;
        Ok(shape
            .faces
            .iter()
            .map(|face| self.listed_names(face))
            .collect())
    }

    /// The face pairs as named edges (mitcad#256), numbered where the same
    /// faces meet more than once; then `extra_edges` on a shape with faces.
    fn edges(
        &self,
        shape: &MockShape,
    ) -> Result<Vec<mitcad_model_base::kernel::EdgeInfo>, KernelError> {
        self.offered("edges", "edge listing")?;
        let names: Vec<EdgeName> = shape
            .edges
            .iter()
            .map(|(a, b)| EdgeName::new(a.clone(), b.clone()))
            .collect();
        let extra: Vec<String> = if shape.faces.is_empty() {
            Vec::new()
        } else {
            self.extra_edges.borrow().clone()
        };
        Ok(names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let repeats = names.iter().filter(|n| *n == name).count();
                let before = names[..i].iter().filter(|n| *n == name).count() as u32;
                let named = if repeats > 1 {
                    name.clone().with_index(before)
                } else {
                    name.clone()
                };
                named.to_string()
            })
            .chain(extra)
            .map(|name| mitcad_model_base::kernel::EdgeInfo {
                name: Some(name),
                curve: "line".to_owned(),
                length: 0.0,
            })
            .collect())
    }

    fn bounding_box(&self, shape: &MockShape) -> Result<Option<BoundingBox>, KernelError> {
        self.offered("bounding_box", "bounding boxes")?;
        self.tight_boxes.set(self.tight_boxes.get() + 1);
        Ok(shape.bounds)
    }

    fn enclosing_box(&self, shape: &MockShape) -> Result<Option<BoundingBox>, KernelError> {
        self.offered("bounding_box", "bounding boxes")?;
        Ok(shape.bounds)
    }

    /// Whether the monitor of `interruptible` is cancelled, for a kernel
    /// whose operations stop then.
    fn stop_requested(&self) -> bool {
        self.stop_on_cancel.get()
            && self
                .interrupt
                .borrow()
                .as_ref()
                .is_some_and(|monitor| monitor.is_cancelled())
    }

    /// The bounding box's volume and centre, when [`MockKernel::measures`].
    fn mass_properties(&self, shape: &MockShape) -> Result<MassProperties, KernelError> {
        self.offered("mass_properties", "mass properties")?;
        if self.replays {
            return Ok(self.replay_measures(shape));
        }
        if !self.measures.get() {
            return Err(KernelError::Unsupported("mass properties"));
        }
        let b = shape
            .bounds
            .ok_or(KernelError::Unsupported("mass properties without bounds"))?;
        let size: [f64; 3] = std::array::from_fn(|i| b.max[i] - b.min[i]);
        Ok(MassProperties {
            volume: size[0] * size[1] * size[2],
            area: 2.0 * (size[0] * size[1] + size[1] * size[2] + size[2] * size[0]),
            center: std::array::from_fn(|i| (b.min[i] + b.max[i]) / 2.0),
        })
    }

    /// The bounding box's volume, area and mass (kg, by the density in
    /// g/cm³), when [`MockKernel::physical`].
    fn physical_properties(
        &self,
        shape: &MockShape,
        density: f64,
    ) -> Result<mitcad_model_base::analysis::PhysicalProperties, KernelError> {
        self.offered("physical_properties", "physical properties")?;
        if self.prism_geometry.get().is_some() {
            return prisms::physical_properties(shape, density);
        }
        if !self.physical.get() {
            return Err(KernelError::Unsupported("physical properties"));
        }
        let b = shape.bounds.ok_or(KernelError::Unsupported(
            "physical properties without bounds",
        ))?;
        let size: [f64; 3] = std::array::from_fn(|i| b.max[i] - b.min[i]);
        let volume = size[0] * size[1] * size[2];
        Ok(mitcad_model_base::analysis::PhysicalProperties {
            volume,
            area: 2.0 * (size[0] * size[1] + size[1] * size[2] + size[2] * size[0]),
            mass: volume / 1e6 * density,
            center_of_mass: std::array::from_fn(|i| (b.min[i] + b.max[i]) / 2.0),
            inertia: [[0.0; 3]; 3],
            principal_moments: [0.0; 3],
            principal_axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        })
    }

    // Measure (mitcad#646, `measures_selections`).

    fn datum_shape(
        &self,
        datum: &mitcad_model_base::datum::Datum,
        size: f64,
    ) -> Result<MockShape, KernelError> {
        self.offered("datum_shape", "datum display")?;
        use mitcad_model_base::datum::Datum;
        if !self.measures_selections.get() {
            return Err(KernelError::Unsupported("datum display"));
        }
        let h = size / 2.0;
        let (kind, points): (&str, Vec<[f64; 3]>) = match datum {
            Datum::Plane(p) => (
                "plane",
                [(-h, -h), (h, -h), (-h, h), (h, h)]
                    .iter()
                    .map(|(u, v)| {
                        std::array::from_fn(|i| p.origin[i] + u * p.x_axis[i] + v * p.y_axis[i])
                    })
                    .collect(),
            ),
            Datum::Axis(a) => (
                "axis",
                [-h, h]
                    .iter()
                    .map(|t| std::array::from_fn(|i| a.origin[i] + t * a.direction[i]))
                    .collect(),
            ),
            Datum::Point(p) => ("point", vec![p.point]),
        };
        Ok(MockShape {
            history: format!("datum({kind})"),
            faces: Vec::new(),
            edges: Vec::new(),
            bounds: points_box(&points),
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    fn measure(
        &self,
        selection: &mitcad_model_base::analysis::Selection<'_, MockShape>,
    ) -> Result<mitcad_model_base::analysis::Measurement, KernelError> {
        self.offered("measure", "measurement")?;
        use mitcad_model_base::topo::TopoName;
        if !self.measures_selections.get() {
            return Err(KernelError::Unsupported("measurement"));
        }
        self.call("measure")?;
        let kind = match selection.name {
            None => "body",
            Some(TopoName::Face(_)) => "face",
            Some(TopoName::Edge(_)) => "edge",
            Some(TopoName::Vertex(_)) => "vertex",
        };
        // An edge's length (mitcad#4708, `measures_edge_lengths`).
        let mut length = None;
        let mut circle = None;
        if self.measures_edge_lengths.get()
            && let Some(TopoName::Edge(edge)) = selection.name
        {
            match self.edge_geometry(selection.shape, edge)? {
                CurveGeometry::Line { start, end } => {
                    length = Some(mitcad_vec3::distance(start, end));
                }
                CurveGeometry::Circle {
                    center,
                    normal,
                    radius,
                    start,
                    end,
                } => {
                    let sweep = if mitcad_vec3::distance(start, end) <= 1e-9 {
                        std::f64::consts::TAU
                    } else {
                        let (u, v) = (
                            mitcad_vec3::sub(start, center),
                            mitcad_vec3::sub(end, center),
                        );
                        let turn = mitcad_vec3::dot(mitcad_vec3::cross(u, v), normal)
                            .atan2(mitcad_vec3::dot(u, v));
                        if turn < 0.0 {
                            turn + std::f64::consts::TAU
                        } else {
                            turn
                        }
                    };
                    length = Some(radius * sweep);
                    circle = Some(mitcad_model_base::analysis::CircleMeasure {
                        center,
                        axis: normal,
                        radius,
                        sweep,
                    });
                }
                CurveGeometry::Other { .. } => {}
            }
        }
        // A round face's circle (mitcad#6677, `nearest_points`).
        if self.nearest_points.get()
            && let Some(TopoName::Face(face)) = selection.name
            && let Ok(cylinder) = self.face_cylinder(selection.shape, face)
        {
            circle = Some(mitcad_model_base::analysis::CircleMeasure {
                center: mitcad_vec3::add_scaled(
                    cylinder.axis.origin,
                    cylinder.axis.direction,
                    cylinder.length / 2.0,
                ),
                axis: cylinder.axis.direction,
                radius: cylinder.radius,
                sweep: 0.0,
            });
        }
        // A face's boundary (mitcad#6005, `measures_face_boundaries`): the
        // edges that bound it, its holes apart where `face_holes` has them.
        let (mut boundary_length, mut outer_boundary_length, mut inner_boundary_length) =
            (None, None, None);
        if self.measures_face_boundaries.get()
            && let Some(TopoName::Face(face)) = selection.name
        {
            let found = self.face_set_edges(selection.shape, std::slice::from_ref(face))?;
            let on_face = |side: Option<usize>| side.is_some_and(|i| found.faces.contains(&i));
            let rim: f64 = found
                .edges
                .iter()
                .filter(|e| {
                    usize::from(on_face(e.faces[0])) + usize::from(on_face(e.faces[1])) == 1
                })
                .map(|e| e.length)
                .sum();
            let holes = self.face_holes.borrow().get(&face.to_string()).copied();
            boundary_length = Some(rim + holes.unwrap_or(0.0));
            if let Some(holes) = holes {
                outer_boundary_length = Some(rim);
                inner_boundary_length = Some(holes);
            }
        }
        Ok(mitcad_model_base::analysis::Measurement {
            kind: kind.to_owned(),
            length,
            circle,
            boundary_length,
            outer_boundary_length,
            inner_boundary_length,
            ..mitcad_model_base::analysis::Measurement::default()
        })
    }

    fn measure_between(
        &self,
        a: &mitcad_model_base::analysis::Selection<'_, MockShape>,
        b: &mitcad_model_base::analysis::Selection<'_, MockShape>,
    ) -> Result<mitcad_model_base::analysis::Separation, KernelError> {
        self.offered("measure_between", "measurement")?;
        use mitcad_vec3::{distance, dot};
        if !self.measures_selections.get() {
            return Err(KernelError::Unsupported("measurement"));
        }
        // Counted (mitcad#716: kept annotations are not measured again).
        self.call("measure_between")?;
        if let Some((left, monitor)) = &*self.cancel_after_measures.borrow()
            && left.fetch_sub(1, Ordering::Relaxed) == 1
        {
            monitor.cancel();
        }
        let (box_a, plane_a) = self.selection_box(a.shape, a.name)?;
        let (box_b, plane_b) = self.selection_box(b.shape, b.name)?;
        let (on_a, on_b) = closest_in_boxes(&box_a, &box_b);
        let angle = match (plane_a, plane_b) {
            (Some(pa), Some(pb)) => Some(dot(pa.normal, pb.normal).clamp(-1.0, 1.0).acos()),
            _ => None,
        };
        Ok(mitcad_model_base::analysis::Separation {
            distance: distance(on_a, on_b),
            on_a,
            on_b,
            inside: false,
            angle,
        })
    }

    // An annotation's arrow on its pick (mitcad#6677, `nearest_points`).
    fn nearest_point(
        &self,
        selection: &mitcad_model_base::analysis::Selection<'_, MockShape>,
        to: [f64; 3],
    ) -> Result<[f64; 3], KernelError> {
        use mitcad_model_base::topo::TopoName;
        use mitcad_vec3::{add_scaled, cross, distance, dot, sub, unit};
        self.offered("nearest_point", "the nearest point of a selection")?;
        if !self.nearest_points.get() {
            return Err(KernelError::Unsupported("the nearest point of a selection"));
        }
        self.call("nearest_point")?;
        if let Some(TopoName::Edge(edge)) = selection.name {
            match self.edge_geometry(selection.shape, edge)? {
                CurveGeometry::Circle {
                    center,
                    normal,
                    radius,
                    start,
                    end,
                } => {
                    let off = sub(to, center);
                    let on = unit(add_scaled(off, normal, -dot(off, normal)))
                        .map_or(start, |radial| add_scaled(center, radial, radius));
                    // An arc from its start to its end about the normal:
                    // the point where it lies within, else the nearer end.
                    let turn = |p: [f64; 3]| {
                        let (u, v) = (sub(start, center), sub(p, center));
                        let angle = dot(cross(u, v), normal).atan2(dot(u, v));
                        if angle < -1e-9 {
                            angle + std::f64::consts::TAU
                        } else {
                            angle
                        }
                    };
                    if distance(start, end) <= 1e-9 || turn(on) <= turn(end) + 1e-9 {
                        return Ok(on);
                    }
                    return Ok(if distance(to, start) <= distance(to, end) {
                        start
                    } else {
                        end
                    });
                }
                CurveGeometry::Line { start, end } => {
                    let along = sub(end, start);
                    let t = (dot(sub(to, start), along) / dot(along, along)).clamp(0.0, 1.0);
                    return Ok(add_scaled(start, along, t));
                }
                CurveGeometry::Other { .. } => {
                    return Err(KernelError::failed("no nearest point on this curve"));
                }
            }
        }
        if let Some(TopoName::Face(face)) = selection.name
            && let Ok(cylinder) = self.face_cylinder(selection.shape, face)
        {
            let axis = cylinder.axis.direction;
            let off = sub(to, cylinder.axis.origin);
            let along = dot(off, axis);
            let foot = add_scaled(
                cylinder.axis.origin,
                axis,
                along.clamp(0.0, cylinder.length),
            );
            let radial = unit(add_scaled(off, axis, -along)).unwrap_or([1.0, 0.0, 0.0]);
            return Ok(add_scaled(foot, radial, cylinder.radius));
        }
        let (bounds, _) = self.selection_box(selection.shape, selection.name)?;
        Ok(std::array::from_fn(|i| {
            to[i].clamp(bounds.min[i], bounds.max[i])
        }))
    }

    // A path pattern's Tangent Chain (mitcad#3419): the chains set.
    fn tangent_chains(
        &self,
        _shape: &MockShape,
        faces: bool,
    ) -> Result<Vec<Vec<String>>, KernelError> {
        self.offered("tangent_chains", "tangent chains")?;
        let chains = self.tangent_edge_chains.borrow();
        if faces || chains.is_empty() {
            return Err(KernelError::Unsupported("tangent chains"));
        }
        Ok(chains.clone())
    }

    fn curves_of(
        &self,
        shape: &MockShape,
        name: &mitcad_model_base::topo::TopoName,
    ) -> Result<Vec<mitcad_model_base::kernel::Curve3>, KernelError> {
        self.offered("curves_of", "edge geometry")?;
        self.call("curves_of")?;
        if let Some(curve) = self.named_curves.borrow().get(&name.to_string()) {
            return Ok(vec![curve.clone()]);
        }
        // A box's edge on its bounds now (mitcad#3118).
        if self.box_edge_curves.get()
            && let mitcad_model_base::topo::TopoName::Edge(edge) = name
        {
            if shape.matching_edges(edge).is_empty() {
                return Ok(Vec::new());
            }
            if let CurveGeometry::Line { start, end } = self.edge_geometry(shape, edge)? {
                return Ok(vec![mitcad_model_base::kernel::Curve3::Line { start, end }]);
            }
        }
        // A face's whole outline (mitcad#3337).
        if let mitcad_model_base::topo::TopoName::Face(face) = name
            && let Some(outline) = self.face_outlines.borrow().get(&face.to_string())
            && shape.has_face(face)
        {
            return Ok(outline.clone());
        }
        // A box's side: the rectangle of the bounds on it (mitcad#3337).
        if self.box_faces.get()
            && self.box_face_outlines.get()
            && let mitcad_model_base::topo::TopoName::Face(face) = name
            && shape.has_face(face)
            && let (Some((axis, high)), Some(bounds)) = (box_side(plain_role(face)), shape.bounds)
        {
            return Ok(box_side_outline(&bounds, axis, high));
        }
        // A round face's circles and seam (mitcad#1265).
        if let mitcad_model_base::topo::TopoName::Face(face) = name
            && let Some(round) = self.round_faces.borrow().get(&face.to_string())
        {
            return Ok(if shape.has_face(face) {
                round.boundary()
            } else {
                Vec::new()
            });
        }
        Ok(if shape.faces.is_empty() {
            Vec::new()
        } else {
            self.curves.borrow().clone()
        })
    }

    fn edge_vertices(
        &self,
        _shape: &MockShape,
        edge: &EdgeName,
    ) -> Result<EdgeVertices, KernelError> {
        self.offered("edge_vertices", "edge vertices")?;
        self.named_edge_vertices
            .borrow()
            .get(&edge.to_string())
            .copied()
            .ok_or(KernelError::Unsupported("edge vertices"))
    }

    fn face_boundary(
        &self,
        _shape: &MockShape,
        face: &FaceName,
    ) -> Result<Vec<(FaceBoundaryRef, mitcad_model_base::kernel::Curve3)>, KernelError> {
        self.offered("face_boundary", "named face boundaries")?;
        Ok(self
            .face_boundaries
            .borrow()
            .get(&face.to_string())
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|(edge, curve)| (edge.into(), curve))
            .collect())
    }

    // FreeCAD import: faces and edges in the shape's order, their curves as
    // `curves_of` gives them; vertices only as `vertices` lists them
    // (mitcad#256).
    fn indexed_element(
        &self,
        shape: &MockShape,
        kind: mitcad_model_base::kernel::ElementKind,
        index: usize,
    ) -> Result<Option<mitcad_model_base::kernel::IndexedElement>, KernelError> {
        self.offered("indexed_element", "elements by index")?;
        use mitcad_model_base::kernel::ElementKind;
        let name = match kind {
            ElementKind::Face => shape
                .faces
                .get(index)
                .map(|f| mitcad_model_base::topo::TopoName::Face(f.clone())),
            ElementKind::Edge => shape.edges.get(index).map(|(a, b)| {
                mitcad_model_base::topo::TopoName::Edge(EdgeName::new(a.clone(), b.clone()))
            }),
            ElementKind::Vertex => {
                if shape.faces.is_empty() {
                    return Ok(None);
                }
                return Ok(self.vertices.borrow().get(index).map(|(name, at)| {
                    mitcad_model_base::kernel::IndexedElement {
                        name: Some(name.clone()),
                        curves: vec![mitcad_model_base::kernel::Curve3::Point(*at)],
                    }
                }));
            }
        };
        let Some(name) = name else {
            return Ok(None);
        };
        Ok(Some(mitcad_model_base::kernel::IndexedElement {
            curves: self.curves_of(shape, &name)?,
            name: Some(name.to_string()),
        }))
    }

    // Data exchange: B-rep data is "<faces> <history>", with
    // `data_holds_bounds` "<faces>@<box> <history>".

    fn import_brep(
        &self,
        feature: FeatureUid,
        data: &[u8],
        first_face: u32,
    ) -> Result<(MockShape, u32), KernelError> {
        self.offered("import_brep", "imported bodies")?;
        self.call("import")?;
        let (mut read, faces) = read_mock_brep(feature, data, first_face)?;
        if self.reads_bounds.get()
            && let Some(bounds) = self.written_bounds.borrow().get(data)
        {
            read.bounds = Some(*bounds);
        }
        Ok((read, faces))
    }

    fn brep_data(&self, shape: &MockShape) -> Result<Vec<u8>, KernelError> {
        self.offered("brep_data", "B-rep data")?;
        if self.replays {
            self.remember_written(shape);
        }
        let place = shape
            .bounds
            .filter(|_| self.data_holds_bounds.get())
            .map_or_else(String::new, |b| {
                let values: Vec<String> = b.min.iter().chain(&b.max).map(f64::to_string).collect();
                format!("@{}", values.join(","))
            });
        let data = format!("{}{place} {}", shape.faces.len(), shape.history).into_bytes();
        if self.reads_bounds.get()
            && let Some(bounds) = shape.bounds
        {
            self.written_bounds
                .borrow_mut()
                .insert(data.clone(), bounds);
        }
        Ok(data)
    }

    fn compound(&self, shapes: &[MockShape]) -> Result<MockShape, KernelError> {
        self.offered("compound", "compounds")?;
        let all: Vec<&MockShape> = shapes.iter().collect();
        let history: Vec<&str> = shapes.iter().map(|s| s.history.as_str()).collect();
        let mut shape = MockShape::merged(format!("compound({})", history.join(",")), &all, &[]);
        shape.parts = shapes.to_vec();
        Ok(shape)
    }

    fn body_kind(&self, shape: &MockShape) -> Result<BodyKind, KernelError> {
        self.offered("body_kind", "body kinds")?;
        Ok(if shape.faces.is_empty() {
            BodyKind::Empty
        } else if shape.history.starts_with("mesh") || shape.history.contains(",mesh") {
            BodyKind::Mesh
        } else if shape.history.contains(",sheet") {
            // An imported surface body ("import(F1:0..4,sheet)").
            BodyKind::Sheet
        } else {
            BodyKind::Solid
        })
    }

    fn read_file(
        &self,
        path: &str,
        options: &ReadOptions,
    ) -> Result<Vec<ImportBody<MockShape>>, KernelError> {
        self.offered("read_file", "reading files")?;
        self.read_units.borrow_mut().push(options.unit_mm);
        self.read_transfer()?;
        self.files
            .borrow()
            .get(path)
            .cloned()
            .ok_or_else(|| KernelError::failed(format!("cannot read {path}")))
    }

    fn write_file(
        &self,
        path: &str,
        bodies: &[ExportBody<'_, MockShape>],
        options: &ExportOptions,
    ) -> Result<(), KernelError> {
        self.offered("write_file", "writing files")?;
        self.call("write")?;
        self.write_units.borrow_mut().push(options.unit);
        self.written_placements
            .borrow_mut()
            .push(bodies.iter().map(|b| b.placements.to_vec()).collect());
        self.written_face_colors
            .borrow_mut()
            .push(bodies.iter().map(|b| b.face_colors.to_vec()).collect());
        self.written.borrow_mut().push((
            path.to_owned(),
            options.format,
            bodies
                .iter()
                .map(|b| (b.name.to_owned(), b.color))
                .collect(),
        ));
        if let Some(bytes) = self.written_file_bytes.get() {
            // A small generator's bytes, the same on every run.
            let mut state = 0x9e37_79b9_u32;
            let data: Vec<u8> = (0..bytes)
                .map(|_| {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (state >> 24) as u8
                })
                .collect();
            std::fs::write(path, data)
                .map_err(|e| KernelError::failed(format!("cannot write {path}: {e}")))?;
        }
        Ok(())
    }

    // Transforms, patterns, mirrors, combine and primitives (F4).

    fn transform_shape(
        &self,
        shape: &MockShape,
        transform: &Transform,
        instance: Option<Instance>,
    ) -> Result<MockShape, KernelError> {
        self.offered("transform_shape", "transforms")?;
        self.hook("transform_shape");
        self.call("transform")?;
        let moved = transformed(shape, transform, instance);
        if self.measures_selections.get() {
            self.moved
                .borrow_mut()
                .push((moved.clone(), shape.clone(), *transform));
        }
        Ok(moved)
    }

    fn unite(&self, shapes: &[&MockShape]) -> Result<MockShape, KernelError> {
        self.offered("unite", "unions")?;
        self.call("unite")?;
        let history = format!(
            "unite({})",
            shapes
                .iter()
                .map(|s| s.history.as_str())
                .collect::<Vec<_>>()
                .join(",")
        );
        let mut united = MockShape::merged(history, shapes, &[]);
        if self.counts_solids.get() {
            // Solids whose bounds meet fused into one, as the solids are
            // counted (mitcad#2986: a join's disconnected pieces).
            let groups = fused_groups(shapes);
            if groups.len() > 1 {
                united.parts = groups;
            }
        } else if shapes.len() > 1 {
            // The shapes stay separate solids, as if they did not touch.
            united.parts = shapes.iter().map(|s| (*s).clone()).collect();
        }
        if self.empty_results.borrow().contains("unite") {
            return Ok(emptied(&united));
        }
        Ok(united)
    }

    fn face_tool(
        &self,
        body: &MockShape,
        faces: &[FaceName],
    ) -> Result<(MockShape, BooleanOp), KernelError> {
        self.offered("face_tool", "patterns of faces")?;
        self.call("face_tool")?;
        let mut tool = MockShape {
            history: format!("faces({})", body.history),
            faces: Vec::new(),
            edges: Vec::new(),
            bounds: body.bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        };
        for face in faces {
            let found: Vec<FaceName> = body
                .faces
                .iter()
                .filter(|f| f.matches(face))
                .cloned()
                .collect();
            if found.is_empty() {
                return Err(KernelError::failed(format!("the body has no face {face}")));
            }
            tool.faces.extend(found);
        }
        let op = if self.voids.get() {
            BooleanOp::Cut
        } else {
            BooleanOp::Join
        };
        Ok((tool, op))
    }

    /// The surfaces set in `surfaces`; else ends and starts of prisms are
    /// planes, as `face_plane` has them, and other faces unsupported.
    fn face_geometry(
        &self,
        shape: &MockShape,
        face: &FaceName,
    ) -> Result<SurfaceGeometry, KernelError> {
        self.offered("face_geometry", "face geometry")?;
        if let Some(reading) = self.prism_geometry.get() {
            return self.prism_surface(reading, shape, face);
        }
        if let Some(surface) = self.surfaces.borrow().get(&face.to_string()) {
            return Ok(surface.clone());
        }
        // A box's side is a plane (mitcad#3337).
        let box_plane = self.box_faces.get()
            && self.box_face_outlines.get()
            && box_side(plain_role(face)).is_some();
        if !box_plane && !matches!(plain_role(face), "end" | "start" | "end_a" | "end_b") {
            return Err(KernelError::Unsupported("face geometry"));
        }
        let plane = self.face_plane(shape, face)?;
        Ok(SurfaceGeometry::Plane {
            origin: plane.origin,
            normal: plane.normal,
        })
    }

    /// The nearest point of a face set in `projected_faces` (a sphere's,
    /// mitcad#1549) and the outward normal there; with `box_faces`, the
    /// point of a box's face (its slab of the bounds) nearest to `near`,
    /// with the face's outward normal (mitcad#1603: a face picked by a
    /// point, as imports find one); other faces have none.
    fn face_point_normal(
        &self,
        shape: &MockShape,
        face: &FaceName,
        near: [f64; 3],
    ) -> Result<mitcad_model_base::datum::SurfacePoint, KernelError> {
        self.offered("face_point_normal", "face normals")?;
        if self.replays {
            if !self.face_listing || !shape.faces.contains(face) {
                return Err(KernelError::Unsupported("face normals"));
            }
            return Ok(self.replay_face_normal(face));
        }
        if let Some(found) = self
            .prism_of(shape)
            .and_then(|p| p.point_normal(face, near))
        {
            return Ok(found);
        }
        if let Some(reading) = self.prism_geometry.get() {
            return prisms::nearest_on(&self.prism_surface(reading, shape, face)?, near);
        }
        if self.cylinder_points.get()
            && let Some(SurfaceGeometry::Cylinder {
                origin,
                axis,
                radius,
            }) = self.surfaces.borrow().get(&face.to_string()).cloned()
        {
            return mock_cylinder_point(
                origin,
                axis,
                radius,
                self.half_cylinders.borrow().get(&face.to_string()).copied(),
                near,
            );
        }
        let sphere = self
            .projected_faces
            .borrow()
            .get(&face.to_string())
            .copied();
        if sphere.is_none() && self.box_faces.get() {
            let side = self.side_of(face);
            let (Some((axis, high)), Some(bounds), true) =
                (side, shape.bounds, shape.has_face(face))
            else {
                return Err(KernelError::Unsupported("face normals"));
            };
            let mut point: [f64; 3] =
                std::array::from_fn(|i| near[i].max(bounds.min[i]).min(bounds.max[i]));
            point[axis] = if high {
                bounds.max[axis]
            } else {
                bounds.min[axis]
            };
            let mut normal = [0.0; 3];
            normal[axis] = if high { 1.0 } else { -1.0 };
            return Ok(mitcad_model_base::datum::SurfacePoint { point, normal });
        }
        if !shape.has_face(face) && self.aliased(shape, face).is_none() {
            return Err(KernelError::failed(format!("the body has no face {face}")));
        }
        let Some((center, radius)) = sphere else {
            return Err(KernelError::Unsupported("face normals"));
        };
        let away = [0, 1, 2].map(|k| near[k] - center[k]);
        let length = (away[0] * away[0] + away[1] * away[1] + away[2] * away[2]).sqrt();
        if length <= 1e-12 {
            return Err(KernelError::failed("the point is the sphere's centre"));
        }
        let normal = away.map(|v| v / length);
        Ok(mitcad_model_base::datum::SurfacePoint {
            point: [0, 1, 2].map(|k| center[k] + radius * normal[k]),
            normal,
        })
    }

    fn primitive(&self, spec: &PrimitiveSpec) -> Result<MockShape, KernelError> {
        self.offered("primitive", "primitives")?;
        self.call("primitive")?;
        let feature = spec.feature;
        let (kind, size, roles): (&str, [f64; 3], &[&str]) = match spec.shape {
            PrimitiveShape::Box {
                length,
                width,
                height,
            } => (
                "box",
                [length, width, height],
                &["bottom", "top", "side0", "side1", "side2", "side3"],
            ),
            PrimitiveShape::Cylinder { radius, height } => (
                "cylinder",
                [radius, radius, height],
                &["bottom", "top", "side0"],
            ),
            PrimitiveShape::Sphere { radius } => ("sphere", [radius; 3], &["side0"]),
            PrimitiveShape::Torus {
                major_radius,
                minor_radius,
            } => (
                "torus",
                [major_radius, minor_radius, minor_radius],
                &["side0"],
            ),
            // A cone has no disc where a radius is zero (mitcad#2239).
            PrimitiveShape::Cone {
                radius,
                top_radius,
                height,
            } => (
                "cone",
                [radius, top_radius, height],
                match (radius > 0.0, top_radius > 0.0) {
                    (true, true) => &["bottom", "top", "side0"],
                    (true, false) => &["bottom", "side0"],
                    _ => &["top", "side0"],
                },
            ),
            // A tube's outside and its bore (mitcad#5761).
            PrimitiveShape::Tube {
                outer_radius,
                inner_radius,
                height,
            } => (
                "tube",
                [outer_radius, inner_radius, height],
                &["bottom", "top", "side0", "side1"],
            ),
        };
        let faces: Vec<FaceName> = roles
            .iter()
            .map(|role| FaceName::new(feature, role, None))
            .collect();
        // A cylinder's round side has its radius (mitcad#1632).
        if let PrimitiveShape::Cylinder { radius, .. } = spec.shape {
            self.hole_radii
                .borrow_mut()
                .insert(FaceName::new(feature, "side0", None).to_string(), radius);
        }
        // So have a tube's outside and its bore (mitcad#5761).
        if let PrimitiveShape::Tube {
            outer_radius,
            inner_radius,
            ..
        } = spec.shape
        {
            let mut radii = self.hole_radii.borrow_mut();
            radii.insert(
                FaceName::new(feature, "side0", None).to_string(),
                outer_radius,
            );
            radii.insert(
                FaceName::new(feature, "side1", None).to_string(),
                inner_radius,
            );
        }
        let edges = faces
            .iter()
            .enumerate()
            .flat_map(|(i, a)| faces[i + 1..].iter().map(move |b| (a.clone(), b.clone())))
            .collect();
        let o = spec.frame.origin;
        let history = format!(
            "{kind}({feature}:{}x{}x{}@{},{},{})",
            number(size[0]),
            number(size[1]),
            number(size[2]),
            number(o[0]),
            number(o[1]),
            number(o[2])
        );
        if kind == "box" && self.half_space_cuts.get() {
            let (x, y) = (spec.frame.x_axis, spec.frame.y_axis);
            let normal = [
                x[1] * y[2] - x[2] * y[1],
                x[2] * y[0] - x[0] * y[2],
                x[0] * y[1] - x[1] * y[0],
            ];
            self.box_planes
                .borrow_mut()
                .insert(history.clone(), (o, normal));
        }
        Ok(MockShape {
            history,
            faces,
            edges,
            bounds: Some(BoundingBox {
                min: o,
                max: std::array::from_fn(|i| {
                    o[i] + match spec.shape {
                        // A cone as wide as its larger radius.
                        PrimitiveShape::Cone {
                            radius, top_radius, ..
                        } if i < 2 => radius.max(top_radius),
                        // A tube as wide as its outside.
                        PrimitiveShape::Tube { outer_radius, .. } if i < 2 => outer_radius,
                        _ => size[i],
                    }
                }),
            }),
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    // Profile features (F1).

    fn extrude_feature(
        &self,
        spec: &ExtrudeFeatureSpec<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        if self.lacks("extrude_feature") {
            return simple_extrude(self, spec);
        }
        self.hook("extrude_feature");
        self.delay_extrusion(spec)?;
        self.specs.borrow_mut().push(describe_extrude(spec));
        if let Ok(shape) = simple_extrude(self, spec) {
            return Ok(self.marked_extrusion(spec, shape));
        }
        // A prism along the first side's distance (or 10 up to a target).
        let length = match spec.side1.end {
            SideEnd::Distance(d) => d,
            SideEnd::Target(_) | SideEnd::Mirrored => 10.0,
        };
        let extrusion = ExtrudeSpec {
            feature: spec.feature,
            frame: spec.frame,
            regions: spec.regions,
            direction: spec.direction,
            start: 0.0,
            end: length,
        };
        let shape = self.extrude(&extrusion)?;
        Ok(self.marked_extrusion(spec, shape))
    }

    fn revolve(&self, spec: &RevolveSpec<'_, MockShape>) -> Result<MockShape, KernelError> {
        self.offered("revolve", "revolve")?;
        self.call("revolve")?;
        self.specs.borrow_mut().push(format!(
            "revolve {} axis {:?} {:?} angles {} {:?} target {}",
            spec.feature,
            spec.axis.origin,
            spec.axis.direction,
            number(spec.angle1),
            spec.angle2,
            spec.target.is_some()
        ));
        let full = spec.target.is_none()
            && spec.angle1 + spec.angle2.unwrap_or(0.0) >= std::f64::consts::TAU - 1e-9;
        let history = format!("revolve({}:{})", spec.feature, number(spec.angle1));
        // Each region turns into a solid of its own, as an extrusion's do.
        let mut parts = Vec::new();
        for region in spec.regions {
            let mut faces = Vec::new();
            let mut edges = Vec::new();
            let start = FaceName::start(spec.feature, region.key.clone());
            let end = FaceName::end(spec.feature, region.key.clone());
            if !full {
                faces.extend([start.clone(), end.clone()]);
            }
            // Where the middle of the profile lies from the axis: a line
            // side nearer the axis than that is a hole's wall (mitcad#1632).
            let (low, high) = region.bounds();
            let middle = revolve_radius(
                &spec.axis,
                spec.frame
                    .point([(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0]),
            )
            .0;
            for segment in region.loops.iter().flat_map(|l| &l.segments) {
                let side = FaceName::side(spec.feature, segment.key.clone());
                if let mitcad_model_base::profile::SegmentGeometry::Line { start, end } =
                    &segment.geometry
                {
                    let (a, b) = (spec.frame.point(*start), spec.frame.point(*end));
                    let ((ra, ta), (rb, tb)) =
                        (revolve_radius(&spec.axis, a), revolve_radius(&spec.axis, b));
                    if (ra - rb).abs() < 1e-9 && ra > 1e-9 && (ta - tb).abs() > 1e-9 {
                        let bottom = ta.min(tb);
                        let d = spec.axis.direction;
                        self.face_cylinders.borrow_mut().insert(
                            side.to_string(),
                            Cylinder {
                                axis: Axis {
                                    origin: std::array::from_fn(|i| {
                                        spec.axis.origin[i] + bottom * d[i]
                                    }),
                                    direction: d,
                                },
                                radius: ra,
                                length: (ta - tb).abs(),
                                internal: middle > ra,
                            },
                        );
                    }
                }
                if !full {
                    edges.push((side.clone(), start.clone()));
                    edges.push((side.clone(), end.clone()));
                }
                faces.push(side);
            }
            parts.push(MockShape {
                history: history.clone(),
                faces,
                edges,
                bounds: None,
                parts: Vec::new(),
                prisms: Vec::new(),
            });
        }
        let mark = self.turn_mark(spec, full);
        if self.fuses_regions.get() {
            parts = fused_regions(parts);
        }
        if parts.len() == 1 {
            let mut shape = parts.remove(0);
            shape.history.push_str(&mark);
            return Ok(shape);
        }
        let all: Vec<&MockShape> = parts.iter().collect();
        let mut shape = MockShape::merged(history + &mark, &all, &[]);
        shape.parts = parts;
        Ok(shape)
    }

    fn hole_tool(&self, spec: &HoleSpec<'_, MockShape>) -> Result<MockShape, KernelError> {
        self.offered("hole_tool", "holes")?;
        self.call("hole")?;
        let end = match &spec.end {
            HoleEnd::Distance(d) => format!("depth {}", number(*d)),
            HoleEnd::ThroughAll => format!("through {} bodies", spec.bodies.len()),
            HoleEnd::ToNext => format!("to next in {} bodies", spec.bodies.len()),
            HoleEnd::Target(bound) => format!(
                "target {} offset {}",
                describe_target(&bound.target),
                number(bound.offset)
            ),
            HoleEnd::OnTarget(bound) => format!(
                "on target {} offset {}",
                describe_target(&bound.target),
                number(bound.offset)
            ),
        };
        let mut text = format!(
            "hole {} at {:?} diameter {:.6} {:?} tip {:?} {end}",
            spec.feature,
            spec.positions
                .iter()
                .map(|p| (p.origin, p.direction))
                .collect::<Vec<_>>(),
            spec.diameter,
            spec.shape,
            spec.tip_angle.map(number)
        );
        if spec.taper != 0.0 {
            text += &format!(" taper {}", number(spec.taper));
        }
        if !spec.slot_ends.is_empty() {
            text += &format!(" slot ends {:?}", spec.slot_ends);
        }
        if spec.pocket_only {
            text += " pocket only";
        }
        // A press fit's section (mitcad#1517) and its faces' parts.
        let press_fit_parts: Option<Vec<String>> = spec.press_fit.map(|fit| match fit {
            mitcad_model_base::kernel::HolePressFit::Polygon {
                sides,
                inscribed,
                angle,
            } => {
                text += &format!(
                    " press fit {sides} sides inscribed {:.6} angle {}",
                    inscribed,
                    number(angle)
                );
                (0..sides).map(|k| format!("flat{k}")).collect()
            }
            mitcad_model_base::kernel::HolePressFit::CrushRibs {
                ribs,
                tips,
                bore,
                angle,
            } => {
                text += &format!(
                    " press fit {ribs} ribs tips {:.6} bore {:.6} angle {}",
                    tips,
                    bore,
                    number(angle)
                );
                (0..ribs)
                    .flat_map(|k| {
                        [
                            format!("wall{k}"),
                            format!("rib{k}.side0"),
                            format!("rib{k}.side1"),
                        ]
                    })
                    .collect()
            }
        });
        // A print shape's roofs (mitcad#1515): each hole's roof direction,
        // or `round`, and a flat roof's sag allowance.
        if let Some(print) = &spec.print_shape {
            let roofs: Vec<String> = print
                .roofs
                .iter()
                .map(|roof| match roof {
                    Some(r) => format!("({}, {}, {})", number(r[0]), number(r[1]), number(r[2])),
                    None => "round".to_owned(),
                })
                .collect();
            text += &format!(" print roofs [{}]", roofs.join(", "));
            match print.flat_roof {
                Some(sag) => text += &format!(" flat roof {sag:.6}"),
                None => text += " teardrop",
            }
        }
        // Print bridging (mitcad#1516): its mode, its layer and the holes it
        // bridges.
        if let Some(bridging) = &spec.bridging {
            text += &format!(
                " bridging {:?} layer {:.6} holes {:?}",
                bridging.mode, bridging.layer, bridging.holes
            );
        }
        self.specs.borrow_mut().push(text);
        let mut faces = Vec::new();
        let mut edges = Vec::new();
        for i in 0..spec.positions.len() {
            let face = |part: &str| FaceName::new(spec.feature, &format!("hole{i}.{part}"), None);
            // A bridged recess's layers' faces.
            if let Some(bridging) = &spec.bridging
                && bridging.holes.get(i).copied().unwrap_or(false)
            {
                faces.push(face("bridge0"));
                if bridging.mode == mitcad_model_base::kernel::BridgeMode::Stepped {
                    faces.extend(
                        ["bridge0.side0", "bridge0.side1", "bridge0.end", "bridge1"]
                            .into_iter()
                            .map(&face),
                    );
                    faces.extend((0..4).map(|k| face(&format!("bridge1.side{k}"))));
                }
            }
            // A roofed hole's roof sides and flat roof besides its wall.
            if let Some(print) = &spec.print_shape
                && print.roofs.get(i).is_some_and(Option::is_some)
            {
                faces.extend([face("roof0"), face("roof1")]);
                if print.flat_roof.is_some() {
                    faces.push(face("roof"));
                }
            }
            if let Some(parts) = &press_fit_parts {
                for part in parts {
                    faces.push(face(part));
                    edges.push((face(part), face("tip")));
                }
                faces.push(face("tip"));
                continue;
            }
            // A nut pocket's flats, floor and roof, and a slot's end
            // (mitcad#1518): a slot takes the second and third flats away.
            if let mitcad_model_base::kernel::HoleShape::NutPocket { offset, slot, .. } = spec.shape
            {
                let has_slot = slot.is_some() || !spec.slot_ends.is_empty();
                for k in 0..6 {
                    if !has_slot || !(1..=2).contains(&k) {
                        faces.push(face(&format!("pocket{k}")));
                    }
                }
                faces.push(face("pocket_floor"));
                if offset > 0.0 {
                    faces.push(face("pocket_roof"));
                }
                if has_slot {
                    faces.push(face("slot_end"));
                }
                if spec.pocket_only {
                    if offset == 0.0 {
                        faces.push(face("top"));
                    }
                    continue;
                }
            }
            if spec.taper == 0.0 {
                self.hole_radii
                    .borrow_mut()
                    .insert(face("wall").to_string(), spec.diameter / 2.0);
            }
            faces.extend([face("wall"), face("tip")]);
            edges.push((face("wall"), face("tip")));
        }
        Ok(MockShape {
            history: format!(
                "hole({}:{}){}",
                spec.feature,
                spec.positions.len(),
                self.bore_marks(spec)
            ),
            faces,
            edges,
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    fn modeled_thread(
        &self,
        body: &MockShape,
        spec: &ThreadSpec<'_>,
    ) -> Result<MockShape, KernelError> {
        self.offered("modeled_thread", "modeled threads")?;
        self.call("thread")?;
        // Extra clearance only when there is some (other specs stay as they were).
        let clearance = if spec.radial_clearance != 0.0 || spec.flank_clearance != 0.0 {
            format!(
                " clearance {:.4}/{:.4}",
                spec.radial_clearance, spec.flank_clearance
            )
        } else {
            String::new()
        };
        // End chamfers and cosmetic threads only when there are some.
        let mut clearance = clearance;
        if !spec.groove {
            clearance += " cosmetic";
        }
        if let Some(chamfer) = &spec.chamfer {
            clearance += &format!(
                " chamfer {:.4} deg {:.4} ends {:?}",
                chamfer.angle.to_degrees(),
                chamfer.diameter,
                chamfer.ends
            );
            // Run-outs along the cones (mitcad#1300), only when there are some.
            if chamfer.runouts.iter().any(|&(low, high)| low || high) {
                clearance += &format!(" runouts {:?}", chamfer.runouts);
            }
        }
        // The ends as cut before mitcad#1300.
        if spec.flat_ends {
            clearance += " flat ends";
        }
        // A fade (mitcad#3136), only when there is one.
        if let Some(fade) = &spec.fade {
            clearance += &format!(" fade {:.4} at {:?}", fade.length, fade.ends);
        }
        // An undercut (mitcad#3137), only when there is one.
        if let Some(undercut) = &spec.undercut {
            clearance += &format!(
                " undercut {:.4}/{:.4}/{:.4} deg {:.4} at {:?}",
                undercut.width,
                undercut.diameter,
                undercut.radius,
                undercut.angle.to_degrees(),
                undercut.ends
            );
            // Its grooves as cut before (mitcad#5242), only then.
            if undercut.flat_ends {
                clearance += " grooves flat";
            }
        }
        // Per face angles (a pattern's copies, mitcad#733).
        if !spec.face_angles.is_empty() {
            clearance += &format!(" angles {:?}", spec.face_angles);
        }
        // A taper pipe thread's taper (mitcad#733).
        if let Some(taper) = &spec.taper {
            clearance += &format!(" taper {:.4} high {}", taper.per_length, taper.high_end);
        }
        // Several starts and a profile other than the 60-degree one
        // (mitcad#893), only when so.
        if spec.starts != 1 {
            clearance += &format!(" starts {}", spec.starts);
        }
        if (spec.flank_angle.to_degrees() - 30.0).abs() > 1e-9 {
            clearance += &format!(" flanks {:.4} deg", spec.flank_angle.to_degrees());
        }
        // Rounded crests and roots (mitcad#4160), only when so.
        if spec.rounding > 0.0 {
            clearance += &format!(" rounded {:.6}", spec.rounding);
        }
        // Its faces whole (mitcad#4833), only when so.
        if spec.whole_faces {
            clearance += " whole faces";
        }
        self.specs.borrow_mut().push(format!(
            "thread {} pitch {} diameters {:.4}/{:.4}/{:.4} angle {:.6} right {} part {:?}{clearance}",
            spec.faces
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(","),
            number(spec.pitch),
            spec.major,
            spec.minor,
            spec.pitch_diameter,
            spec.angle,
            spec.right_handed,
            spec.part
        ));
        let mut shape = MockShape {
            history: format!("thread({},{})", body.history, number(spec.pitch)),
            ..body.clone()
        };
        for (i, face) in spec.faces.iter().enumerate() {
            let named = |role: &str| {
                FaceName::new(
                    spec.feature,
                    role,
                    Some(RoleKey::Face(Box::new(face.clone()))),
                )
            };
            let ends = spec.chamfer.as_ref().and_then(|c| c.ends.get(i).copied());
            let (low, high) = ends.unwrap_or((false, false));
            if spec.groove {
                if !self.thread_pieces.get() {
                    shape.faces.push(named("thread"));
                }
                if let Ok(cylinder) = self.cylinder_of(body, face) {
                    let crest = if cylinder.internal {
                        spec.minor / 2.0 + spec.radial_clearance
                    } else {
                        spec.major / 2.0 - spec.radial_clearance
                    };
                    let length = cylinder.length;
                    let (from, to) = match spec.part {
                        None => (0.0, length),
                        Some((l, offset, true)) => (length - offset - l, length - offset),
                        Some((l, offset, false)) => (offset, offset + l),
                    };
                    if self.thread_pieces.get() {
                        self.thread_pieces_on(
                            &mut shape,
                            &named,
                            face,
                            (from, to),
                            length,
                            spec.pitch,
                            (low, high),
                        );
                    }
                    let span = if (crest - cylinder.radius).abs() > 1e-7 {
                        // As the OCCT facade: a crest off the face (a
                        // class's diameter, a radial clearance) takes all
                        // of it along the part (mitcad#433): what lies
                        // outside the part is left (mitcad#628).
                        match (from > 1e-9, to < length - 1e-9) {
                            (true, true) => Some((0.0, length)),
                            (true, false) => Some((0.0, from)),
                            (false, true) => Some((to, length)),
                            (false, false) => None,
                        }
                    } else {
                        // A crest on the face leaves it between the cones
                        // of the end chamfers, which reach it.
                        let depth = spec.chamfer.as_ref().map_or(0.0, |c| {
                            (cylinder.radius - c.diameter / 2.0).abs() / c.angle.tan()
                        });
                        Some((
                            if low { depth } else { 0.0 },
                            length - if high { depth } else { 0.0 },
                        ))
                    };
                    // Kept from the bounds' bottom, as `face_cylinder`
                    // reads it (the face may be what an earlier thread
                    // left).
                    let base = cylinder.axis.origin[2] - body.bounds.map_or(0.0, |b| b.min[2]);
                    match span {
                        Some((a, b)) => {
                            self.face_spans.borrow_mut().insert(
                                (shape.history.clone(), face.to_string()),
                                (base + a, base + b),
                            );
                        }
                        None => shape.faces.retain(|f| f != face),
                    }
                }
            }
            if low {
                shape.faces.push(named("thread_chamfer_low"));
            }
            if high {
                shape.faces.push(named("thread_chamfer_high"));
            }
            // A cosmetic taper pipe thread's cone (mitcad#733). As the OCCT
            // facade, a partial thread's cone takes the face along its part
            // (mitcad#5137): what is left of the face lies outside it (over
            // the whole face the cone is taken to leave the face, unless
            // `taper_takes_whole_face` takes it as the facade does,
            // mitcad#5554).
            if spec.taper.is_some() && !spec.groove {
                let whole = spec.part.is_none() && self.taper_takes_whole_face.get();
                if !whole {
                    shape.faces.push(named("thread_taper"));
                }
                if whole {
                    // All faces of the facade's taper tool take the cone's
                    // name; where the cone meets the hole's closed end, the
                    // tool's flat end leaves a ring of it on the body too.
                    // So the cone's name has two pieces (FaceNamer::finish
                    // numbers them): the ring `#0`, the cone `#1`.
                    for piece in [0, 1] {
                        let mut taper = named("thread_taper");
                        taper.split = vec![piece];
                        shape.faces.push(taper);
                    }
                    shape.faces.retain(|f| f != face);
                } else if let (Some((l, offset, high)), Ok(cylinder)) =
                    (spec.part, self.cylinder_of(body, face))
                {
                    let length = cylinder.length;
                    let (from, to) = if high {
                        (length - offset - l, length - offset)
                    } else {
                        (offset, offset + l)
                    };
                    let span = match (from > 1e-9, to < length - 1e-9) {
                        (true, true) => Some((0.0, length)),
                        (true, false) => Some((0.0, from)),
                        (false, true) => Some((to, length)),
                        (false, false) => None,
                    };
                    let base = cylinder.axis.origin[2] - body.bounds.map_or(0.0, |b| b.min[2]);
                    match span {
                        Some((a, b)) => {
                            self.face_spans.borrow_mut().insert(
                                (shape.history.clone(), face.to_string()),
                                (base + a, base + b),
                            );
                        }
                        None => shape.faces.retain(|f| f != face),
                    }
                }
            }
            // An undercut's groove at an end of the face (mitcad#3137), as
            // the OCCT facade names its faces.
            let undercut = spec.undercut.as_ref().and_then(|u| u.ends.get(i));
            if undercut.is_some_and(|&(low, high)| low || high) {
                shape.faces.push(named("thread_undercut"));
            }
        }
        Ok(shape)
    }

    /// End caps lie on the top and bottom of the bounds.
    fn face_plane(&self, shape: &MockShape, face: &FaceName) -> Result<Plane, KernelError> {
        self.offered("face_plane", "face planes")?;
        if !shape.has_face(face) {
            return Err(KernelError::failed(format!("the body has no face {face}")));
        }
        let bounds = shape.bounds.ok_or(KernelError::failed("no bounds"))?;
        if self.measures_selections.get()
            && let Some(plane) = self.side_planes.borrow().get(&plain_face(face).to_string())
        {
            return Ok(*plane);
        }
        if let Some((_, plane)) = self.room_side(shape, face) {
            return Ok(plane);
        }
        if self.box_faces.get()
            && let Some((axis, high)) = box_side(plain_role(face))
        {
            let mut origin: [f64; 3] =
                std::array::from_fn(|i| (bounds.min[i] + bounds.max[i]) / 2.0);
            origin[axis] = if high {
                bounds.max[axis]
            } else {
                bounds.min[axis]
            };
            let mut normal = [0.0; 3];
            normal[axis] = if high { 1.0 } else { -1.0 };
            return Ok(Plane { origin, normal });
        }
        let middle = |z: f64| {
            [
                (bounds.min[0] + bounds.max[0]) / 2.0,
                (bounds.min[1] + bounds.max[1]) / 2.0,
                z,
            ]
        };
        match plain_role(face) {
            "end" | "end_b" => Ok(Plane {
                origin: middle(bounds.max[2]),
                normal: [0.0, 0.0, 1.0],
            }),
            "start" | "end_a" => Ok(Plane {
                origin: middle(bounds.min[2]),
                normal: [0.0, 0.0, -1.0],
            }),
            _ => Err(KernelError::failed(format!("face {face} is not planar"))),
        }
    }

    /// With `box_faces` (mitcad#524): each face's slab of the bounds (a
    /// box's face), else the bounds.
    fn face_boxes(&self, shape: &MockShape) -> Result<Vec<[[f64; 3]; 2]>, KernelError> {
        self.offered("face_boxes", "face boxes")?;
        if !self.box_faces.get() {
            let points = self.piece_points.borrow();
            if points.is_empty() {
                return Err(KernelError::Unsupported("face boxes"));
            }
            let bounds = shape.bounds.ok_or(KernelError::failed("no bounds"))?;
            return Ok(shape
                .faces
                .iter()
                .map(|face| {
                    let name = face.to_string();
                    points
                        .iter()
                        .find(|(b, n, _)| *b == bounds && *n == name)
                        .map_or([bounds.min, bounds.max], |(_, _, p)| [*p, *p])
                })
                .collect());
        }
        let bounds = shape.bounds.ok_or(KernelError::failed("no bounds"))?;
        Ok(shape
            .faces
            .iter()
            .map(|face| {
                let (mut lo, mut hi) = (bounds.min, bounds.max);
                if let Some((axis, high)) = box_side(plain_role(face)) {
                    let at = if high {
                        bounds.max[axis]
                    } else {
                        bounds.min[axis]
                    };
                    lo[axis] = at;
                    hi[axis] = at;
                }
                [lo, hi]
            })
            .collect())
    }

    /// With `copies_by_bounds` (mitcad#1588): the centres of the bounds'
    /// six faces, as one face named after the shape's first.
    fn face_points(&self, shape: &MockShape) -> Result<Vec<FacePoints>, KernelError> {
        self.offered("face_points", "points inside faces")?;
        if self.replays {
            return Ok(Self::replay_face_points(shape));
        }
        if !self.copies_by_bounds.get() {
            return Err(KernelError::Unsupported("points inside faces"));
        }
        let b = shape.bounds.ok_or(KernelError::failed("no bounds"))?;
        let middle: [f64; 3] = std::array::from_fn(|i| (b.min[i] + b.max[i]) / 2.0);
        let mut points = Vec::with_capacity(6);
        for axis in 0..3 {
            for at in [b.min[axis], b.max[axis]] {
                let mut point = middle;
                point[axis] = at;
                points.push(point);
            }
        }
        Ok(vec![FacePoints {
            name: shape
                .faces
                .first()
                .map_or_else(|| "box".to_owned(), ToString::to_string),
            points,
        }])
    }

    /// With `copies_by_bounds` (mitcad#1588): each point's distance from
    /// the surface of the bounds.
    fn boundary_distances(
        &self,
        shape: &MockShape,
        points: &[[f64; 3]],
    ) -> Result<Vec<f64>, KernelError> {
        self.offered("boundary_distances", "distances to faces")?;
        if self.replays {
            return Ok(self.replay_distances(shape, points));
        }
        if !self.copies_by_bounds.get() {
            return Err(KernelError::Unsupported("distances to faces"));
        }
        let b = shape.bounds.ok_or(KernelError::failed("no bounds"))?;
        Ok(points
            .iter()
            .map(|p| {
                let inside = (0..3).all(|i| p[i] >= b.min[i] && p[i] <= b.max[i]);
                if inside {
                    (0..3)
                        .map(|i| (p[i] - b.min[i]).min(b.max[i] - p[i]))
                        .fold(f64::INFINITY, f64::min)
                } else {
                    (0..3)
                        .map(|i| (b.min[i] - p[i]).max(p[i] - b.max[i]).max(0.0))
                        .map(|d| d * d)
                        .sum::<f64>()
                        .sqrt()
                }
            })
            .collect())
    }

    /// With `copies_by_bounds` (Point Cloud Deviation, mitcad#2240):
    /// whether each point lies strictly inside the bounds of a solid (a
    /// sheet or mesh body is refused, as it encloses nothing).
    fn points_inside(
        &self,
        shape: &MockShape,
        points: &[[f64; 3]],
    ) -> Result<Vec<bool>, KernelError> {
        self.offered("points_inside", "point classification")?;
        if self.replays {
            self.probes.fetch_add(1, Ordering::SeqCst);
            return Err(KernelError::Unsupported("point classification"));
        }
        if let Some(prism) = self.prism_of(shape) {
            return Ok(points.iter().map(|p| prism.inside(*p)).collect());
        }
        if !self.copies_by_bounds.get() {
            return Err(KernelError::Unsupported("point classification"));
        }
        let b = shape.bounds.ok_or(KernelError::failed("no bounds"))?;
        let hollows = self.hollows.borrow();
        let within =
            |p: &[f64; 3], b: &BoundingBox| (0..3).all(|i| p[i] > b.min[i] && p[i] < b.max[i]);
        Ok(points
            .iter()
            .map(|p| within(p, &b) && !hollows.iter().any(|hollow| within(p, hollow)))
            .collect())
    }

    /// With `copies_by_bounds` (mitcad#2240): each point's distance from
    /// the surface of the bounds and the nearest point of it. Faces named
    /// (mitcad#2265) are the bounds' sides they lie on: an end cap the top
    /// or bottom, a box's face its side (`box_side`); the nearest point is
    /// then on the nearest of those rectangles. A name the shape lacks, or
    /// one on no side of the bounds, is an error.
    fn boundary_nearest(
        &self,
        shape: &MockShape,
        faces: &[FaceName],
        points: &[[f64; 3]],
    ) -> Result<Vec<(f64, [f64; 3])>, KernelError> {
        self.offered("boundary_nearest", "closest points on faces")?;
        if !self.copies_by_bounds.get() {
            return Err(KernelError::Unsupported("closest points on faces"));
        }
        let b = shape.bounds.ok_or(KernelError::failed("no bounds"))?;
        if !faces.is_empty() {
            let mut sides = Vec::with_capacity(faces.len());
            for face in faces {
                if !shape.has_face(face) {
                    return Err(KernelError::failed(format!("the body has no face {face}")));
                }
                let side = match plain_role(face) {
                    "end" | "end_b" => Some((2, true)),
                    "start" | "end_a" => Some((2, false)),
                    role => box_side(role),
                };
                sides.push(side.ok_or_else(|| {
                    KernelError::failed(format!("face {face} lies on no side of the bounds"))
                })?);
            }
            return Ok(points
                .iter()
                .map(|p| {
                    sides
                        .iter()
                        .map(|&(axis, high)| {
                            let mut q: [f64; 3] =
                                std::array::from_fn(|i| p[i].clamp(b.min[i], b.max[i]));
                            q[axis] = if high { b.max[axis] } else { b.min[axis] };
                            let d = (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt();
                            (d, q)
                        })
                        .min_by(|a, c| a.0.total_cmp(&c.0))
                        .expect("a face")
                })
                .collect());
        }
        Ok(points
            .iter()
            .map(|p| {
                let inside = (0..3).all(|i| p[i] >= b.min[i] && p[i] <= b.max[i]);
                let mut q: [f64; 3] = std::array::from_fn(|i| p[i].clamp(b.min[i], b.max[i]));
                if inside {
                    // Onto the nearest face of the box.
                    let (axis, to) = (0..3)
                        .flat_map(|i| [(i, b.min[i]), (i, b.max[i])])
                        .min_by(|a, c| (p[a.0] - a.1).abs().total_cmp(&(p[c.0] - c.1).abs()))
                        .expect("six faces");
                    q[axis] = to;
                }
                let d = (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt();
                (d, q)
            })
            .collect())
    }

    /// With `box_faces` (mitcad#524): where the segment enters and leaves
    /// the bounds.
    fn segment_crossings(
        &self,
        shape: &MockShape,
        from: [f64; 3],
        to: [f64; 3],
    ) -> Result<Vec<(f64, bool)>, KernelError> {
        self.offered("segment_crossings", "segment crossings")?;
        let filled = self.filled.borrow();
        let mut boxes = filled.iter();
        if let Some((_, boxes)) =
            boxes.find(|(name, _)| shape.faces.iter().any(|face| face.to_string() == **name))
        {
            return Ok(filled_crossings(boxes, from, to));
        }
        if let Some(prism) = self.prism_of(shape) {
            return Ok(prism.crossings(from, to));
        }
        if let Some(floor) = self.blind_hole_floor.get()
            && (0..2)
                .all(|i| (from[i] - floor[i]).abs() <= 1e-6 && (to[i] - floor[i]).abs() <= 1e-6)
        {
            let dz = to[2] - from[2];
            let t = (floor[2] - from[2]) / dz;
            return Ok(if t > 0.0 && t < 1.0 {
                vec![(t, dz < 0.0)]
            } else {
                Vec::new()
            });
        }
        if let Some(found) = self.opening_crossings(shape, from, to) {
            return Ok(found);
        }
        if let Some(found) = self.hollow_crossings(shape, from, to) {
            return Ok(found);
        }
        if let Some(bore) = self.tube_bore.get() {
            return Ok(shape
                .bounds
                .map(|b| tube_crossings(&b, bore, from, to))
                .unwrap_or_default());
        }
        if let Some(wall) = self.square_tube_walls.get() {
            return Ok(shape
                .bounds
                .map(|b| {
                    square_tube_crossings(&b, wall, from, to, self.square_tube_inner_reversed.get())
                })
                .unwrap_or_default());
        }
        if !self.box_faces.get() {
            return Err(KernelError::Unsupported("segment crossings"));
        }
        let Some(b) = shape.bounds else {
            return Ok(Vec::new());
        };
        Ok(filled_crossings(&[b], from, to))
    }

    /// With `box_faces`: each segment's [`Kernel::segment_crossings`] (a cut
    /// sheet's material behind its outline, mitcad#853).
    fn segments_crossings(
        &self,
        shape: &MockShape,
        segments: &[([f64; 3], [f64; 3])],
    ) -> Result<Vec<Vec<(f64, bool)>>, KernelError> {
        self.offered("segments_crossings", "crossings of several segments")?;
        segments
            .iter()
            .map(|(from, to)| self.segment_crossings(shape, *from, *to))
            .collect()
    }

    /// Side faces of closed curves and hole walls are cylinders along z,
    /// as wide as the bounds; hole walls are internal.
    fn face_cylinder(&self, shape: &MockShape, face: &FaceName) -> Result<Cylinder, KernelError> {
        self.offered("face_cylinder", "face cylinders")?;
        if self.replays && !self.face_listing {
            return Err(KernelError::Unsupported("face cylinders"));
        }
        self.cylinder_of(shape, face)
    }

    // Sweeps, lofts, pipes, coils, ribs and webs (F3): shapes with the
    // OCCT facade's face names, the spec described in `specs`.

    fn sweep(&self, spec: &SweepSpec<'_>) -> Result<MockShape, KernelError> {
        self.offered("sweep", "sweeps")?;
        self.call("sweep")?;
        self.given_outlines.borrow_mut().push((
            spec.feature,
            spec.regions
                .iter()
                .map(|region| outline_in_space(&spec.frame, region))
                .collect(),
        ));
        if let Some(mitcad_model_base::sweeps::PathFrame::Auxiliary { curve, .. }) = spec.path_frame
        {
            self.guide_paths
                .borrow_mut()
                .push((spec.feature, curve.to_vec()));
        }
        self.swept_paths
            .borrow_mut()
            .push((spec.feature, spec.path.to_vec()));
        self.swept_frames
            .borrow_mut()
            .push((spec.feature, spec.frame));
        self.given_profiles.borrow_mut().push((
            spec.feature,
            spec.regions
                .iter()
                .map(|region| GivenProfile::region(&spec.frame, region))
                .collect(),
        ));
        let names: Vec<&str> = spec.path.iter().map(|p| p.name.as_str()).collect();
        self.specs.borrow_mut().push(format!(
            "sweep {} path {} extents {} {} {:?} twist {} taper {} rail {}",
            spec.feature,
            names.join(","),
            number(spec.extent1),
            number(spec.extent2),
            spec.orientation,
            number(spec.twist),
            number(spec.taper),
            spec.guide.map_or_else(
                || "none".to_owned(),
                |g| format!(
                    "{} {:?}",
                    g.rail
                        .iter()
                        .map(|p| p.name.as_str())
                        .collect::<Vec<_>>()
                        .join(","),
                    g.scaling
                )
            )
        ));
        // A fixed binormal (mitcad#397), when one is given.
        if let Some(b) = spec.binormal
            && let Some(last) = self.specs.borrow_mut().last_mut()
        {
            last.push_str(&format!(
                " binormal {} {} {}",
                number(b[0]),
                number(b[1]),
                number(b[2])
            ));
        }
        // A second rail and an end scale (mitcad#464), when given.
        if let Some(last) = self.specs.borrow_mut().last_mut() {
            if let Some(rail2) = spec.guide.and_then(|g| g.rail2) {
                let names: Vec<&str> = rail2.iter().map(|p| p.name.as_str()).collect();
                last.push_str(&format!(" rail2 {}", names.join(",")));
            }
            if spec.end_scale != 1.0 {
                last.push_str(&format!(" end scale {}", number(spec.end_scale)));
            }
            // The plane rule of the rails' points (mitcad#469).
            if spec
                .guide
                .is_some_and(|g| g.point == mitcad_model_base::sweeps::RailPoint::Plane)
            {
                last.push_str(" rail point plane");
            }
            // A Frenet or auxiliary frame (mitcad#539).
            match spec.path_frame {
                Some(mitcad_model_base::sweeps::PathFrame::Frenet) => {
                    last.push_str(" frame frenet")
                }
                Some(mitcad_model_base::sweeps::PathFrame::Auxiliary { curve, curvilinear }) => {
                    let names: Vec<&str> = curve.iter().map(|p| p.name.as_str()).collect();
                    last.push_str(&format!(
                        " frame auxiliary {}{}",
                        names.join(","),
                        if curvilinear { " curvilinear" } else { "" }
                    ));
                }
                Some(mitcad_model_base::sweeps::PathFrame::ConstantBinormal(b)) => {
                    last.push_str(&format!(
                        " frame constant binormal {} {} {}",
                        number(b[0]),
                        number(b[1]),
                        number(b[2])
                    ));
                }
                None => {}
            }
            // Points as profiles (mitcad#4115).
            for (tip, end) in spec.tips.iter().zip(["start", "end"]) {
                if let Some(p) = tip {
                    last.push_str(&format!(
                        " {end} tip {} {} {}",
                        number(p[0]),
                        number(p[1]),
                        number(p[2])
                    ));
                }
            }
            // As before MitCad 0.97 (mitcad#7741).
            if spec.older_start {
                last.push_str(" with its older start");
            }
        }
        let around = mitcad_model_base::curves::is_closed(spec.path)
            && spec.extent1 + spec.extent2 >= 1.0 - 1e-9;
        let mut faces = Vec::new();
        let mut edges = Vec::new();
        for region in spec.regions {
            let caps = [
                FaceName::start(spec.feature, region.key.clone()),
                FaceName::end(spec.feature, region.key.clone()),
            ];
            if !around {
                faces.extend(caps.clone());
            }
            for segment in region.loops.iter().flat_map(|l| &l.segments) {
                let side = FaceName::side(spec.feature, segment.key.clone());
                if !around {
                    for cap in &caps {
                        edges.push((side.clone(), cap.clone()));
                    }
                }
                faces.push(side);
            }
        }
        Ok(MockShape {
            history: format!("sweep({}:{})", spec.feature, names.join(",")),
            faces,
            edges,
            bounds: self.swept_bounds.get(),
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    // Sweeps along guide surfaces (mitcad#157): the sweep's spec line ends
    // with the faces.

    fn surface_sweep(
        &self,
        spec: &SweepSpec<'_>,
        surfaces: &[mitcad_model_base::sweeps::GuideSurface<'_, MockShape>],
    ) -> Result<MockShape, KernelError> {
        self.offered("surface_sweep", "sweeps along guide surfaces")?;
        for surface in surfaces {
            if !surface.body.faces.contains(surface.face) {
                return Err(KernelError::Failed(format!(
                    "guide surface {} does not exist",
                    surface.face
                )));
            }
        }
        let shape = self.sweep(spec)?;
        let faces: Vec<String> = surfaces.iter().map(|s| s.face.to_string()).collect();
        if let Some(line) = self.specs.borrow_mut().last_mut() {
            line.push_str(&format!(" surfaces {}", faces.join(",")));
        }
        Ok(shape)
    }

    fn loft(&self, spec: &LoftSpec<'_, MockShape>) -> Result<MockShape, KernelError> {
        self.offered("loft", "lofts")?;
        self.call("loft")?;
        self.given_outlines.borrow_mut().push((
            spec.feature,
            spec.sections
                .iter()
                .filter_map(|section| match section {
                    LoftSection::Region { frame, region } => Some(outline_in_space(frame, region)),
                    LoftSection::Chain { curves, .. } => Some(ends_in_space(curves)),
                    LoftSection::Point(_) | LoftSection::Face { .. } => None,
                })
                .collect(),
        ));
        if let Some(centerline) = spec.centerline {
            self.guide_paths
                .borrow_mut()
                .push((spec.feature, centerline.to_vec()));
        }
        for rail in &spec.rails {
            self.swept_paths
                .borrow_mut()
                .push((spec.feature, rail.to_vec()));
        }
        for section in &spec.sections {
            if let LoftSection::Region { frame, .. } = section {
                self.swept_frames.borrow_mut().push((spec.feature, *frame));
            }
        }
        let chains: Vec<Vec<PathCurve>> = spec
            .sections
            .iter()
            .filter_map(|section| match section {
                LoftSection::Chain { curves, .. } => Some(curves.to_vec()),
                _ => None,
            })
            .collect();
        if !chains.is_empty() {
            self.swept_chains.borrow_mut().push((spec.feature, chains));
        }
        self.given_profiles.borrow_mut().push((
            spec.feature,
            spec.sections
                .iter()
                .map(|section| match section {
                    LoftSection::Region { frame, region } => GivenProfile::region(frame, region),
                    LoftSection::Chain { curves, normal } => GivenProfile::chain(curves, *normal),
                    LoftSection::Point(p) => GivenProfile {
                        normal: None,
                        points: vec![*p],
                    },
                    LoftSection::Face { .. } => GivenProfile {
                        normal: None,
                        points: Vec::new(),
                    },
                })
                .collect(),
        ));
        let frames = spec.sections.iter().filter_map(|section| match section {
            LoftSection::Region { frame, .. } => Some(*frame),
            _ => None,
        });
        self.loft_frames
            .borrow_mut()
            .push((spec.feature, frames.collect()));
        let describe = |section: &LoftSection<'_, MockShape>| match section {
            LoftSection::Region { region, .. } => format!("region {}", region.key),
            LoftSection::Face { face, .. } => format!("face {face}"),
            LoftSection::Point(p) => format!("point {p:?}"),
            // A chain of curves (mitcad#2345), its plane when it has one.
            LoftSection::Chain { curves, normal } => {
                let chain = describe_chains(std::slice::from_ref(&curves.to_vec()));
                match normal {
                    Some(n) => format!(
                        "chain {chain} normal {} {} {}",
                        number(n[0]),
                        number(n[1]),
                        number(n[2])
                    ),
                    None => format!("chain {chain}"),
                }
            }
        };
        let names = |path: &[PathCurve]| {
            path.iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(",")
        };
        let mut text = format!(
            "loft {} sections {} ruled {} closed {} centerline {}",
            spec.feature,
            spec.sections
                .iter()
                .map(describe)
                .collect::<Vec<_>>()
                .join("; "),
            spec.ruled,
            spec.closed,
            spec.centerline.map_or_else(|| "none".to_owned(), names)
        );
        if !spec.solid {
            text += " surface";
        }
        // Rails and end conditions only when there are any.
        if !spec.rails.is_empty() {
            let rails: Vec<String> = spec.rails.iter().map(|r| names(r)).collect();
            text += &format!(" rails {}", rails.join("; "));
        }
        for (which, end, face) in [
            ("start", spec.start, spec.start_face.as_ref()),
            ("end", spec.end, spec.end_face.as_ref()),
        ] {
            if !matches!(end.kind, LoftEndKind::Free | LoftEndKind::PointSharp) {
                text += &format!(
                    " {which} {:?} angle {} weight {}",
                    end.kind, end.angle, end.weight
                );
            }
            // A Direction end by quarters round a whole circle (mitcad#2794).
            if end.quarters {
                text += " quarters";
            }
            // A Perpendicular end's face (mitcad#2345).
            if let Some(face) = face {
                text += &format!(" face {}", face.face);
            }
        }
        // A frame along the centre line (mitcad#543).
        match spec.centerline_frame {
            Some(mitcad_model_base::sweeps::PathFrame::Frenet) => text += " frame frenet",
            Some(mitcad_model_base::sweeps::PathFrame::Auxiliary { curve, curvilinear }) => {
                text += &format!(
                    " frame auxiliary {}{}",
                    names(curve),
                    if curvilinear { " curvilinear" } else { "" }
                );
            }
            Some(mitcad_model_base::sweeps::PathFrame::ConstantBinormal(b)) => {
                text += &format!(
                    " frame constant binormal {} {} {}",
                    number(b[0]),
                    number(b[1]),
                    number(b[2])
                );
            }
            None => {}
        }
        // Reverse Edge Pairing of open chains (mitcad#4438).
        if spec.reverse_pairing {
            text += " reverse pairing";
        }
        // Two faces' openings lofted through (mitcad#5928).
        if spec.keep_opening {
            text += " keep opening";
        }
        // The parallel orientation along the centre line (mitcad#547).
        if spec.centerline_parallel {
            text += " parallel";
        }
        // Tangent Edges: Merge (mitcad#2162).
        if spec.merge_tangent_edges {
            text += " tangent_edges merge";
        }
        // Matching points, each match's points in order, and the inner
        // sections crossed at right angles (mitcad#4669).
        for points in &spec.matches {
            let points: Vec<String> = points
                .iter()
                .map(|p| format!("{} {} {}", number(p[0]), number(p[1]), number(p[2])))
                .collect();
            text += &format!(" match {}", points.join(" / "));
        }
        if !spec.perpendicular_at.is_empty() {
            let at: Vec<String> = spec
                .perpendicular_at
                .iter()
                .map(ToString::to_string)
                .collect();
            text += &format!(" perpendicular at {}", at.join(","));
        }
        self.specs.borrow_mut().push(text);
        // Chains of curves (mitcad#2345): a sheet as loft_sheet's, also
        // after a point section (mitcad#4290).
        if let Some(curves) = spec.sections.iter().find_map(|section| match section {
            LoftSection::Chain { curves, .. } => Some(curves),
            _ => None,
        }) {
            return Ok(sheet_of_chains(
                format!("loft({}:{})", spec.feature, spec.sections.len()),
                spec.feature,
                &[curves.to_vec()],
            ));
        }
        let key = |section: &LoftSection<'_, MockShape>| match section {
            LoftSection::Region { region, .. } => Some(RoleKey::Region(region.key.clone())),
            LoftSection::Face { face, .. } => Some(RoleKey::Face(Box::new((*face).clone()))),
            LoftSection::Point(_) | LoftSection::Chain { .. } => None,
        };
        let mut faces = Vec::new();
        for section in &spec.sections {
            match section {
                // A hollow loft's holes (mitcad#3207) make the opening's
                // sides.
                LoftSection::Region { region, .. } => {
                    for segment in region.loops.iter().flat_map(|l| &l.segments) {
                        faces.push(FaceName::side(spec.feature, segment.key.clone()));
                    }
                    break;
                }
                LoftSection::Face { face, .. } => {
                    faces.push(FaceName::new(
                        spec.feature,
                        "side",
                        Some(RoleKey::Face(Box::new((*face).clone()))),
                    ));
                    break;
                }
                LoftSection::Point(_) | LoftSection::Chain { .. } => {}
            }
        }
        if !spec.closed {
            for (role, section) in [
                ("start", spec.sections.first()),
                ("end", spec.sections.last()),
            ] {
                if let Some(key) = section.and_then(key) {
                    faces.push(FaceName::new(spec.feature, role, Some(key)));
                }
            }
        }
        Ok(MockShape {
            history: format!("loft({}:{})", spec.feature, spec.sections.len()),
            faces,
            edges: Vec::new(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    fn pipe(&self, spec: &PipeSpec<'_>) -> Result<MockShape, KernelError> {
        self.offered("pipe", "pipes")?;
        self.call("pipe")?;
        let names: Vec<&str> = spec.path.iter().map(|p| p.name.as_str()).collect();
        self.pipe_paths
            .borrow_mut()
            .push((spec.feature, spec.path.to_vec()));
        // Rounded corners (mitcad#1448) only where asked, so that the
        // specs of mitered pipes read as before.
        let corners = match spec.corners {
            PipeCorners::Mitered => String::new(),
            other => format!(" corners {other:?}"),
        };
        self.specs.borrow_mut().push(format!(
            "pipe {} path {} extents {} {} {:?} size {} thickness {:?}{}",
            spec.feature,
            names.join(","),
            number(spec.extent1),
            number(spec.extent2),
            spec.section,
            number(spec.size),
            spec.thickness,
            corners
        ));
        let sides = match spec.section {
            PipeSection::Circular => 1,
            PipeSection::Square => 4,
            PipeSection::Triangular => 3,
        };
        let mut faces: Vec<FaceName> = (0..sides)
            .map(|i| FaceName::new(spec.feature, &format!("side{i}"), None))
            .collect();
        if spec.thickness.is_some() {
            faces.extend(
                (0..sides).map(|i| FaceName::new(spec.feature, &format!("inner{i}"), None)),
            );
        }
        faces.extend(["start", "end"].map(|role| FaceName::new(spec.feature, role, None)));
        Ok(MockShape {
            history: format!("pipe({}:{})", spec.feature, names.join(",")),
            faces,
            edges: Vec::new(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    fn coil(&self, spec: &CoilSpec) -> Result<MockShape, KernelError> {
        self.offered("coil", "coils")?;
        self.call("coil")?;
        // Flat ends (mitcad#3361), only when there are any.
        let ends = if spec.ends.iter().all(|a| *a == 0.0) {
            String::new()
        } else {
            let angles: Vec<String> = spec.ends.iter().map(|a| number(*a)).collect();
            format!(" ends {}", angles.join(" "))
        };
        // The setbacks of a coil with ends (mitcad#8169), likewise.
        let ends = if spec.setbacks == [0.0; 2] {
            ends
        } else {
            let [start, end] = spec.setbacks.map(number);
            format!("{ends} setbacks {start} {end}")
        };
        // The whole faces' names (mitcad#7056), only when asked for.
        let whole = if spec.whole_names { " whole names" } else { "" };
        self.specs.borrow_mut().push(format!(
            "coil {} at {:?} axis {:?} diameter {} revolutions {} pitch {} angle {} spiral {} \
             clockwise {} {:?} {:?} size {}{ends}{whole}",
            spec.feature,
            spec.frame.origin,
            spec.frame.normal(),
            number(spec.diameter),
            number(spec.revolutions),
            number(spec.pitch),
            number(spec.angle),
            spec.spiral,
            spec.clockwise,
            spec.section,
            spec.position,
            number(spec.size)
        ));
        let mut faces = vec![
            FaceName::new(spec.feature, "start", None),
            FaceName::new(spec.feature, "end", None),
        ];
        faces.push(FaceName::new(spec.feature, "side0", None));
        Ok(MockShape {
            history: format!("coil({})", spec.feature),
            faces,
            edges: Vec::new(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    fn rib(&self, spec: &RibSpec<'_, MockShape>) -> Result<MockShape, KernelError> {
        self.offered("rib", "ribs and webs")?;
        self.call("rib")?;
        let chains: Vec<String> = spec
            .chains
            .iter()
            .map(|c| {
                c.iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .collect();
        // Extend Ends (mitcad#1746) only when on, so older specs read as before.
        let mut extend = if spec.extend_ends {
            format!(" extend_ends offset {}", number(spec.end_offset))
        } else {
            String::new()
        };
        // A Direction (mitcad#1746) only when given.
        if let Some(d) = spec.direction {
            extend.push_str(&format!(
                " direction [{}, {}, {}]",
                number(d[0]),
                number(d[1]),
                number(d[2])
            ));
        }
        // A Draft Angle (mitcad#2102) only when not 0.
        if spec.draft_angle != 0.0 {
            extend.push_str(&format!(" draft {}", number(spec.draft_angle)));
        }
        // Normal to Curves' far side (mitcad#2398) only when given: each
        // piece by its curve's name (`corner` for a round corner) and ends.
        if !spec.far.is_empty() {
            let point =
                |p: [f64; 3]| format!("[{}, {}, {}]", number(p[0]), number(p[1]), number(p[2]));
            let pieces: Vec<String> = spec
                .far
                .iter()
                .map(|f| {
                    let kind = if f.corner { "corner" } else { "end" };
                    match mitcad_model_base::curves::curve_ends(&f.curve.curve) {
                        Some((s, e)) => {
                            format!("{kind}({}) {} {}", f.curve.name, point(s), point(e))
                        }
                        None => format!("{kind}({})", f.curve.name),
                    }
                })
                .collect();
            extend.push_str(&format!(" far {}", pieces.join("; ")));
        }
        self.specs.borrow_mut().push(format!(
            "{} {} chains {} thickness {} {:?} depth {:?} flip {} bodies {}{extend}",
            if spec.web { "web" } else { "rib" },
            spec.feature,
            chains.join("; "),
            number(spec.thickness),
            spec.location,
            spec.depth,
            spec.flip,
            spec.bodies.len()
        ));
        let mut faces = Vec::new();
        for curve in spec.chains.iter().flatten() {
            let key = RoleKey::Segment(SegmentKey::closed(
                mitcad_model_base::ids::EntityUid::parse_curve(&curve.name)
                    .unwrap_or(mitcad_model_base::ids::EntityUid(0)),
            ));
            let role = if spec.web { "wall1" } else { "side" };
            faces.push(FaceName::new(spec.feature, role, Some(key)));
        }
        Ok(MockShape {
            history: format!("{}({})", if spec.web { "web" } else { "rib" }, spec.feature),
            faces,
            edges: Vec::new(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    /// The points set in `vertex_points` (mitcad#55); with `box_faces` and
    /// `box_vertices` a box's corner on its bounds (mitcad#5789).
    fn vertex_point(
        &self,
        shape: &MockShape,
        vertex: &mitcad_model_base::topo::VertexName,
    ) -> Result<mitcad_model_base::datum::Vec3, KernelError> {
        self.offered("vertex_point", "vertex positions")?;
        if self.prism_geometry.get().is_some() {
            return self.prism_corner(shape, vertex);
        }
        if let Some(point) = self.vertex_points.borrow().get(&vertex.to_string()) {
            return Ok(*point);
        }
        if self.box_faces.get()
            && self.box_vertices.get()
            && let Some(bounds) = shape.bounds
            && vertex.faces().iter().all(|f| shape.has_face(f))
        {
            let mut corner: [Option<f64>; 3] = [None; 3];
            for face in vertex.faces() {
                if let Some((axis, high)) = box_side(plain_role(face))
                    && corner[axis].is_none()
                {
                    corner[axis] = Some(if high {
                        bounds.max[axis]
                    } else {
                        bounds.min[axis]
                    });
                }
            }
            if let [Some(x), Some(y), Some(z)] = corner {
                return Ok([x, y, z]);
            }
        }
        Err(KernelError::failed(format!(
            "the body has no vertex {vertex}"
        )))
    }

    /// The names set in `vertices_before_merge` (mitcad#8151), by the vertex
    /// and ` <piece> whole` for each joined piece.
    fn vertex_before_merge(
        &self,
        _shape: &MockShape,
        vertex: &mitcad_model_base::topo::VertexName,
        joined: &[mitcad_model_base::topo::FaceName],
    ) -> Result<Option<mitcad_model_base::topo::VertexName>, KernelError> {
        self.offered("vertex_before_merge", "vertices before a merge")?;
        let mut asked = vertex.to_string();
        for piece in joined {
            asked.push_str(&format!(" {piece} whole"));
        }
        let names = self.vertices_before_merge.borrow();
        Ok(names.get(&asked).and_then(|name| name.parse().ok()))
    }

    /// The names set in `edges_before_merge` (W-768).
    fn edge_before_merge(
        &self,
        _shape: &MockShape,
        edge: &mitcad_model_base::topo::EdgeName,
    ) -> Result<
        Option<mitcad_model_base::kernel::BeforeMerge<mitcad_model_base::topo::EdgeName>>,
        KernelError,
    > {
        Ok(before_merge_of(
            &self.edges_before_merge.borrow(),
            &edge.to_string(),
        ))
    }

    /// The names set in `faces_before_merge` (W-768).
    fn face_before_merge(
        &self,
        _shape: &MockShape,
        face: &mitcad_model_base::topo::FaceName,
    ) -> Result<
        Option<mitcad_model_base::kernel::BeforeMerge<mitcad_model_base::topo::FaceName>>,
        KernelError,
    > {
        Ok(before_merge_of(
            &self.faces_before_merge.borrow(),
            &face.to_string(),
        ))
    }

    /// With `edge_paths` (mitcad#3981): along the edges' curves, joined end
    /// to end from the free end of the first, by arc length; beyond the
    /// ends straight on along the tangent there.
    fn path_point(
        &self,
        shape: &MockShape,
        edges: &[EdgeName],
        at: mitcad_model_base::datum::PathParameter,
    ) -> Result<mitcad_model_base::datum::PathPoint, KernelError> {
        self.offered("path_point", "paths")?;
        if self.prism_geometry.get().is_some() {
            return self.prism_path_point(shape, edges, at);
        }
        use mitcad_model_base::datum::{PathParameter, PathPoint};
        if !self.edge_paths.get() || edges.is_empty() {
            return Err(KernelError::Unsupported("paths"));
        }
        let mut pieces = Vec::with_capacity(edges.len());
        for edge in edges {
            pieces.push(
                MockPiece::of(&self.edge_geometry(shape, edge)?)
                    .ok_or(KernelError::Unsupported("paths"))?,
            );
        }
        let near = |a: [f64; 3], b: [f64; 3]| mitcad_vec3::distance(a, b) <= 1e-6;
        if pieces.len() > 1 {
            let (s1, e1) = pieces[1].ends();
            let (s0, _) = pieces[0].ends();
            if near(s0, s1) || near(s0, e1) {
                pieces[0].reversed = true;
            }
            for i in 1..pieces.len() {
                let (_, before) = pieces[i - 1].ends();
                let (start, _) = pieces[i].ends();
                pieces[i].reversed = !near(start, before);
            }
        }
        let total: f64 = pieces.iter().map(|p| p.length).sum();
        let s = match at {
            PathParameter::Fraction(f) => f * total,
            PathParameter::Length(l) => l,
            PathParameter::Near(p) => {
                let mut best = (f64::INFINITY, 0.0);
                let mut before = 0.0;
                for piece in &pieces {
                    let local = piece.nearest(p);
                    let d = mitcad_vec3::distance(piece.at(local).0, p);
                    if d < best.0 {
                        best = (d, before + local);
                    }
                    before += piece.length;
                }
                best.1
            }
        };
        let mut before = 0.0;
        for (i, piece) in pieces.iter().enumerate() {
            if s <= before + piece.length || i + 1 == pieces.len() {
                let (point, tangent) = piece.at(s - before);
                return Ok(PathPoint { point, tangent });
            }
            before += piece.length;
        }
        Err(KernelError::Unsupported("paths"))
    }

    /// Every edge is a line along x from the bounds' low corner, unless
    /// `edge_curves` says otherwise.
    fn edge_geometry(
        &self,
        shape: &MockShape,
        edge: &EdgeName,
    ) -> Result<CurveGeometry, KernelError> {
        self.offered("edge_geometry", "edge geometry")?;
        if self.replays && !self.edge_curves.borrow().contains_key(&edge.to_string()) {
            return Err(KernelError::Unsupported("edge geometry"));
        }
        if self.prism_geometry.get().is_some() {
            return self.prism_curve(shape, edge);
        }
        if shape.matching_edges(edge).is_empty() {
            return Err(KernelError::failed(format!("the body has no edge {edge}")));
        }
        if let Some(curve) = self.prism_of(shape).and_then(|p| p.edge(edge)) {
            return Ok(curve);
        }
        // A copied open edge (mitcad#6374).
        if let Some(curve) = self.free_edge_copies.borrow().get(&shape.history) {
            return Ok(curve.clone());
        }
        if let Some(curve) = self.edge_curves.borrow().get(&edge.to_string()) {
            return Ok(curve.clone());
        }
        // A round face's rim on a planar face square to its axis
        // (mitcad#6677, `nearest_points`): it moves with that face.
        if self.nearest_points.get() {
            let [a, b] = edge.faces();
            for (round, flat) in [(a, b), (b, a)] {
                if let (Ok(cylinder), Ok(plane)) = (
                    self.face_cylinder(shape, round),
                    self.face_plane(shape, flat),
                ) {
                    let axis = cylinder.axis.direction;
                    let from = cylinder.axis.origin;
                    if mitcad_vec3::dot(axis, plane.normal).abs() < 1.0 - 1e-9 {
                        continue;
                    }
                    let level = mitcad_vec3::dot(mitcad_vec3::sub(plane.origin, from), axis);
                    let center = mitcad_vec3::add_scaled(from, axis, level);
                    // (The mock's cylinders stand along z.)
                    let start = mitcad_vec3::add_scaled(center, [1.0, 0.0, 0.0], cylinder.radius);
                    return Ok(CurveGeometry::Circle {
                        center,
                        normal: axis,
                        radius: cylinder.radius,
                        start,
                        end: start,
                    });
                }
            }
        }
        // A box's edge on its bounds (mitcad#1814).
        if self.box_faces.get()
            && self.box_edges.get()
            && let Some(bounds) = shape.bounds
        {
            let [a, b] = edge.faces();
            if let (Some((axis_a, high_a)), Some((axis_b, high_b))) =
                (self.side_of(a), self.side_of(b))
                && axis_a != axis_b
            {
                let along = 3 - axis_a - axis_b;
                let at = |axis: usize, high: bool| {
                    if high {
                        bounds.max[axis]
                    } else {
                        bounds.min[axis]
                    }
                };
                let mut start = [0.0; 3];
                start[axis_a] = at(axis_a, high_a);
                start[axis_b] = at(axis_b, high_b);
                let mut end = start;
                start[along] = bounds.min[along];
                end[along] = bounds.max[along];
                return Ok(CurveGeometry::Line { start, end });
            }
        }
        let start = shape.bounds.map_or([0.0; 3], |b| b.min);
        Ok(CurveGeometry::Line {
            start,
            end: [start[0] + 1.0, start[1], start[2]],
        })
    }

    /// Box letters of "Mock Sans" (any other family falls back to it): a
    /// 0.5 x 0.7 em block; `O`-like letters have one counter, `B` and `8`
    /// two, `C` and `S` a curved top (a quadratic piece), `~` an outline
    /// with a gap (bounds no profile); 0.7 em advance.
    fn font_glyphs(&self, request: &FontRequest<'_>) -> Result<FontGlyphs, KernelError> {
        self.offered("font_glyphs", "sketch text")?;
        if self.replays && !self.fonts {
            return Err(KernelError::Unsupported("sketch text"));
        }
        self.call("font_glyphs")?;
        let rect = |x0: f64, y0: f64, x1: f64, y1: f64, ccw: bool| {
            let mut corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
            if !ccw {
                corners.reverse();
            }
            (0..4)
                .map(|i| vec![corners[i], corners[(i + 1) % 4]])
                .collect::<Vec<_>>()
        };
        // "Mock Strokes" (mitcad#3465): letters drawn as overlapping strokes,
        // as some fonts draw them (`stroke_glyph`).
        let strokes = request.family == "Mock Strokes";
        let glyphs = request
            .text
            .chars()
            .map(|c| {
                let outer = rect(0.1, 0.0, 0.6, 0.7, true);
                if strokes && let Some(contours) = stroke_glyph(c) {
                    return Glyph {
                        advance: 0.7,
                        contours,
                    };
                }
                let contours = match c {
                    ' ' | '\n' => Vec::new(),
                    'O' | 'o' | '0' | 'A' | 'a' | 'D' | 'e' | 'P' | 'R' | 'Q' | 'd' | 'b' => {
                        vec![outer, rect(0.25, 0.2, 0.45, 0.5, false)]
                    }
                    'B' | '8' => vec![
                        outer,
                        rect(0.25, 0.1, 0.45, 0.3, false),
                        rect(0.25, 0.4, 0.45, 0.6, false),
                    ],
                    'C' | 'S' => vec![vec![
                        vec![[0.1, 0.0], [0.6, 0.0]],
                        vec![[0.6, 0.0], [0.6, 0.7]],
                        vec![[0.6, 0.7], [0.35, 0.95], [0.1, 0.7]],
                        vec![[0.1, 0.7], [0.1, 0.0]],
                    ]],
                    // An outline whose pieces do not join (mitcad#1993).
                    '~' => vec![vec![
                        vec![[0.1, 0.0], [0.6, 0.0]],
                        vec![[0.6, 0.1], [0.6, 0.7]],
                        vec![[0.6, 0.7], [0.1, 0.7]],
                        vec![[0.1, 0.7], [0.1, 0.0]],
                    ]],
                    _ => vec![outer],
                };
                Glyph {
                    advance: match c {
                        '\n' => 0.0,
                        ' ' => 0.35,
                        _ => 0.7,
                    },
                    contours,
                }
            })
            .collect();
        Ok(FontGlyphs {
            family: if strokes { "Mock Strokes" } else { "Mock Sans" }.to_owned(),
            fallback: !(request.family.is_empty() || request.family == "Mock Sans" || strokes),
            ascender: 0.75,
            descender: -0.25,
            cap_height: 0.0,
            line_spacing: 1.2,
            glyphs,
        })
    }

    /// The test fonts of `data/fonts` as installed (mitcad#473): Liberation
    /// Sans and Noto Sans Arabic.
    fn font_source(
        &self,
        request: &FontRequest<'_>,
    ) -> Result<mitcad_model_base::kernel::FontSource, KernelError> {
        self.offered("font_source", "font files of installed fonts")?;
        let file = match request.family {
            "Liberation Sans" => "LiberationSans-Regular.ttf",
            "Noto Sans Arabic" => "NotoSansArabic-Regular.ttf",
            _ => return Err(KernelError::failed("not installed")),
        };
        Ok(mitcad_model_base::kernel::FontSource {
            family: request.family.to_owned(),
            path: format!("{}/../model/data/fonts/{file}", env!("CARGO_MANIFEST_DIR")),
            index: 0,
            synthetic_italic: request.italic,
        })
    }

    // Model warnings (P9).

    fn notes(&self, shape: &MockShape) -> Vec<String> {
        self.notes
            .borrow()
            .iter()
            .filter(|(op, _)| shape.history.starts_with(&format!("{op}(")))
            .map(|(_, note)| note.clone())
            .collect()
    }

    fn infos(&self, shape: &MockShape) -> Vec<String> {
        self.infos
            .borrow()
            .iter()
            .filter(|(op, _)| shape.history.starts_with(&format!("{op}(")))
            .map(|(_, info)| info.clone())
            .collect()
    }

    // The result store (P7d): a shape as JSON.

    fn shape_bytes(&self, shape: &MockShape) -> Result<Vec<u8>, KernelError> {
        self.offered("shape_bytes", "storing shapes")?;
        self.call("shape_bytes")?;
        Ok(serde_json::to_vec(&StoredMock::new(shape)).expect("mock shapes serialize"))
    }

    fn shape_from_bytes(&self, bytes: &[u8]) -> Result<MockShape, KernelError> {
        self.offered("shape_from_bytes", "reading stored shapes")?;
        self.call("shape_from_bytes")?;
        serde_json::from_slice::<StoredMock>(bytes)
            .map(StoredMock::shape)
            .map_err(|e| KernelError::failed(format!("not a stored mock shape: {e}")))
    }

    /// A kilobyte a face, so that tests can reckon with the memory budget.
    fn shape_memory(&self, shape: &MockShape) -> u64 {
        if self.lacks("shape_memory") {
            return 0;
        }
        1000 * shape.faces.len() as u64
    }

    // Warm opens (mitcad#858): a shape's "display meshes" are its face
    // names, given back only to a shape of the same faces; stored shapes
    // stay packed only with `lazy`.

    fn display_mesh_bytes(&self, shape: &MockShape) -> Result<Vec<u8>, KernelError> {
        self.offered("display_mesh_bytes", "storing display meshes")?;
        self.call("display_mesh_bytes")?;
        Ok(serde_json::to_vec(&shape.faces).expect("face names serialize"))
    }

    fn restore_display_mesh(&self, shape: &MockShape, bytes: &[u8]) -> Result<usize, KernelError> {
        self.offered("restore_display_mesh", "restoring display meshes")?;
        self.call("restore_display_mesh")?;
        let faces: Vec<FaceName> = serde_json::from_slice(bytes)
            .map_err(|e| KernelError::failed(format!("not mock display meshes: {e}")))?;
        if faces != shape.faces {
            return Err(KernelError::failed(
                "the display meshes are another shape's",
            ));
        }
        Ok(faces.len())
    }

    fn shape_unpacker(
        &self,
    ) -> Result<mitcad_model_base::kernel::ShapeUnpacker<MockShape>, KernelError> {
        self.offered("shape_unpacker", "unpacking stored shapes later")?;
        if !self.lazy.get() {
            return Err(KernelError::Unsupported("unpacking stored shapes later"));
        }
        Ok(mitcad_model_base::kernel::ShapeUnpacker {
            unpack: |bytes| {
                serde_json::from_slice::<StoredMock>(bytes)
                    .map(StoredMock::shape)
                    .map_err(|e| KernelError::failed(format!("not a stored mock shape: {e}")))
            },
            stand_in: || MockShape {
                history: "packed".to_owned(),
                faces: Vec::new(),
                edges: Vec::new(),
                bounds: None,
                parts: Vec::new(),
                prisms: Vec::new(),
            },
        })
    }

    // Cancellation inside an operation (P7e).

    fn interruptible<R>(&self, monitor: &Arc<RecomputeMonitor>, f: impl FnOnce() -> R) -> R {
        *self.calls.borrow_mut().entry("interruptible").or_default() += 1;
        let outer = self.interrupt.replace(Some(monitor.clone()));
        let result = f();
        self.interrupt.replace(outer);
        result
    }

    // Triangle meshes for 3D printing (3MF export, mitcad#13).

    /// The shape's bounding box as a closed mesh of 12 triangles facing
    /// outwards; the tolerances go to `mesh_tolerances`.
    fn triangle_mesh(
        &self,
        shape: &MockShape,
        tolerance: &mitcad_model_base::exchange::MeshTolerance,
    ) -> Result<mitcad_model_base::exchange::TriangleMesh, KernelError> {
        self.offered("triangle_mesh", "triangle meshes")?;
        self.call("triangle_mesh")?;
        if self.meshes_wait_for_cancel.get()
            && let Some(monitor) = &*self.interrupt.borrow()
            && Self::cancelled_in_time(monitor)
        {
            return Err(KernelError::failed(
                "triangle_mesh: the operation was canceled",
            ));
        }
        self.mesh_tolerances.borrow_mut().push(*tolerance);
        if let Some(mesh) = self.shape_meshes.borrow().get(&shape.history) {
            return Ok(mesh.clone());
        }
        let Some(bounds) = shape.bounds else {
            return Ok(mitcad_model_base::exchange::TriangleMesh::default());
        };
        let corner = |i: usize| {
            std::array::from_fn(|axis| {
                if (i >> axis) & 1 == 1 {
                    bounds.max[axis]
                } else {
                    bounds.min[axis]
                }
            })
        };
        let quads = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        Ok(mitcad_model_base::exchange::TriangleMesh {
            vertices: (0..8).map(corner).collect(),
            triangles: quads
                .iter()
                .flat_map(|q: &[u32; 4]| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
                .collect(),
        })
    }

    /// The shape's bounding box, each face of [`MockShape::faces`] (six
    /// without any) a side of the box (the sides in turn: -Z, +Z, -Y, +Y,
    /// -X, +X; with `box_faces` a box's face the side it lies on,
    /// mitcad#6902) of two triangles with its own four vertices and the
    /// side's normal; the tolerances go to `mesh_tolerances`. A textured mesh
    /// body's (`textured_triangle_body`) vertices have texture coordinates
    /// (mitcad#1874): x and y across the box, 0 to 1.
    fn face_meshes(
        &self,
        shape: &MockShape,
        tolerance: &mitcad_model_base::exchange::MeshTolerance,
    ) -> Result<mitcad_model_base::exchange::FaceMeshes, KernelError> {
        self.offered("face_meshes", "face meshes")?;
        self.call("face_meshes")?;
        self.mesh_tolerances.borrow_mut().push(*tolerance);
        if let Some(mesh) = self.shape_face_meshes.borrow().get(&shape.history) {
            return Ok(mesh.clone());
        }
        let Some(bounds) = shape.bounds else {
            return Ok(mitcad_model_base::exchange::FaceMeshes::default());
        };
        let corner = |i: u32| -> [f64; 3] {
            std::array::from_fn(|axis| {
                if (i >> axis) & 1 == 1 {
                    bounds.max[axis]
                } else {
                    bounds.min[axis]
                }
            })
        };
        let sides: [([u32; 4], [f64; 3]); 6] = [
            ([0, 2, 3, 1], [0.0, 0.0, -1.0]),
            ([4, 5, 7, 6], [0.0, 0.0, 1.0]),
            ([0, 1, 5, 4], [0.0, -1.0, 0.0]),
            ([2, 6, 7, 3], [0.0, 1.0, 0.0]),
            ([0, 4, 6, 2], [-1.0, 0.0, 0.0]),
            ([1, 3, 7, 5], [1.0, 0.0, 0.0]),
        ];
        let mut mesh = mitcad_model_base::exchange::FaceMeshes::default();
        let count = if shape.faces.is_empty() {
            6
        } else {
            shape.faces.len()
        };
        for face in 0..count {
            let (quad, normal) = sides[self.meshed_side(shape, face)];
            let first = mesh.vertices.len() as u32;
            for i in quad {
                mesh.vertices.push(corner(i));
                mesh.normals.push(normal);
            }
            mesh.triangles
                .extend([[first, first + 1, first + 2], [first, first + 2, first + 3]]);
            mesh.face_triangles.push(2);
        }
        if shape.history.contains("mesh textured") {
            let across = |p: [f64; 3], axis: usize| {
                let size = bounds.max[axis] - bounds.min[axis];
                if size > 0.0 {
                    (p[axis] - bounds.min[axis]) / size
                } else {
                    0.0
                }
            };
            mesh.uvs = mesh
                .vertices
                .iter()
                .map(|&p| [across(p, 0), across(p, 1)])
                .collect();
        }
        Ok(mesh)
    }

    // FreeCAD helices (mitcad#4).

    fn helix(
        &self,
        spec: &mitcad_model_base::sweeps::HelixSpec<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        self.offered("helix", "helices")?;
        self.call("helix")?;
        let growth = if spec.growth == 0.0 {
            String::new()
        } else {
            // FreeCAD 0.21's construction (mitcad#2818) as "freecad 0.21".
            let freecad = match (spec.freecad, spec.freecad_0_21) {
                (true, true) => " freecad 0.21",
                (true, false) => " freecad",
                _ => "",
            };
            format!(
                " growth {} flip {}{freecad}",
                number(spec.growth),
                spec.flip
            )
        };
        let ends = if spec.ends.iter().all(|a| *a == 0.0) {
            String::new()
        } else {
            let angles: Vec<String> = spec.ends.iter().map(|a| number(*a)).collect();
            format!(" ends {}", angles.join(" "))
        };
        let shift = if spec.piece_shift == 0.0 {
            String::new()
        } else {
            format!(" shift {}", number(spec.piece_shift))
        };
        self.specs.borrow_mut().push(format!(
            "helix {} axis {:?} {:?} pitch {} revolutions {} left {}{growth}{ends}{shift}",
            spec.feature,
            spec.origin,
            spec.direction,
            number(spec.pitch),
            number(spec.revolutions),
            spec.left_handed
        ));
        let mut faces = Vec::new();
        for region in spec.regions {
            faces.push(FaceName::start(spec.feature, region.key.clone()));
            faces.push(FaceName::end(spec.feature, region.key.clone()));
            for segment in region.loops.iter().flat_map(|l| &l.segments) {
                faces.push(FaceName::side(spec.feature, segment.key.clone()));
            }
        }
        // Pieces' seams shifted (mitcad#235): in the history too.
        let history = if spec.piece_shift == 0.0 {
            format!("helix({})", spec.feature)
        } else {
            format!("helix({} shift {})", spec.feature, number(spec.piece_shift))
        };
        Ok(MockShape {
            history,
            faces,
            edges: Vec::new(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    // Definitions evaluated in parallel (the .f3d import, mitcad#95): a
    // kernel with the same settings, its own calls and requests.
    fn fork(&self) -> Option<Self> {
        if self.lacks("fork") {
            return None;
        }
        // Not with the hooks of a test that counts or blocks calls.
        if self.on_call.borrow().is_some() || self.extrusions_out_of_memory.get() > 0 {
            return None;
        }
        Some(MockKernel {
            measures: self.measures.clone(),
            end_cones: self.end_cones.clone(),
            spans_along: self.spans_along.clone(),
            shape_cones: self.shape_cones.clone(),
            sampled_edges: self.sampled_edges.clone(),
            body_curves: self.body_curves.clone(),
            fail: self.fail.clone(),
            fail_text: self.fail_text.clone(),
            boolean_fail_targets: self.boolean_fail_targets.clone(),
            boolean_fail_tools: self.boolean_fail_tools.clone(),
            intersect_empty_tools: self.intersect_empty_tools.clone(),
            out_of_memory: self.out_of_memory.clone(),
            touch: self.touch.clone(),
            join_parts: self.join_parts.clone(),
            split: self.split.clone(),
            lose: self.lose.clone(),
            voids: self.voids.clone(),
            insertion_axis_incomplete: self.insertion_axis_incomplete.clone(),
            symmetry_undecided: self.symmetry_undecided.clone(),
            symmetry_runs_out: self.symmetry_runs_out.clone(),
            surfaces: self.surfaces.clone(),
            files: self.files.clone(),
            notes: self.notes.clone(),
            note_places: self.note_places.clone(),
            infos: self.infos.clone(),
            remarks: self.remarks.clone(),
            curves: self.curves.clone(),
            named_curves: self.named_curves.clone(),
            face_boundaries: self.face_boundaries.clone(),
            edge_curves: self.edge_curves.clone(),
            vertex_points: self.vertex_points.clone(),
            vertices_before_merge: self.vertices_before_merge.clone(),
            edges_before_merge: self.edges_before_merge.clone(),
            faces_before_merge: self.faces_before_merge.clone(),
            middles: self.middles.clone(),
            vertices: self.vertices.clone(),
            hole_radii: self.hole_radii.clone(),
            face_cylinders: self.face_cylinders.clone(),
            shape_cylinders: self.shape_cylinders.clone(),
            shape_meshes: self.shape_meshes.clone(),
            face_spans: self.face_spans.clone(),
            measures_selections: self.measures_selections.clone(),
            side_planes: self.side_planes.clone(),
            box_holes: self.box_holes.clone(),
            cuts_sections: self.cuts_sections.clone(),
            cuts_along_legs: self.cuts_along_legs.clone(),
            sections: self.sections.clone(),
            // (The recompute's workers evaluate any feature on a fork,
            // mitcad#842: every setting goes along.)
            workers: self.workers.clone(),
            stop_on_cancel: self.stop_on_cancel.clone(),
            meshes_wait_for_cancel: self.meshes_wait_for_cancel.clone(),
            unsupported: self.unsupported.clone(),
            piece_boxes: self.piece_boxes.clone(),
            half_space_cuts: self.half_space_cuts.clone(),
            box_planes: self.box_planes.clone(),
            cuts_keep_bounds: self.cuts_keep_bounds.clone(),
            cut_edges: self.cut_edges.clone(),
            box_faces: self.box_faces.clone(),
            stitch_closes: self.stitch_closes.clone(),
            split_faces: self.split_faces.clone(),
            piece_points: self.piece_points.clone(),
            physical: self.physical.clone(),
            rings_take_overlaps: self.rings_take_overlaps.clone(),
            face_areas: self.face_areas.clone(),
            item_boxes: self.item_boxes.clone(),
            split_bounds: self.split_bounds.clone(),
            split_patch_bounds: self.split_patch_bounds.clone(),
            lists_geometry: self.lists_geometry.clone(),
            thread_pieces: self.thread_pieces.clone(),
            face_aliases: Arc::clone(&self.face_aliases),
            tube_bore: self.tube_bore.clone(),
            blind_hole_floor: self.blind_hole_floor.clone(),
            round_faces: self.round_faces.clone(),
            empty_results: self.empty_results.clone(),
            open_until: self.open_until.clone(),
            surface_boxes: self.surface_boxes.clone(),
            extrusion_axes: self.extrusion_axes.clone(),
            extrusion_directions: Arc::clone(&self.extrusion_directions),
            crossing: self.crossing.clone(),
            intersects_by_bounds: self.intersects_by_bounds.clone(),
            projected_faces: self.projected_faces.clone(),
            copies_by_bounds: self.copies_by_bounds.clone(),
            prism_profiles: self.prism_profiles.clone(),
            prisms: Arc::clone(&self.prisms),
            face_gaps: self.face_gaps.clone(),
            cuts_by_bounds: self.cuts_by_bounds.clone(),
            joins_by_bounds: self.joins_by_bounds.clone(),
            flex_problems: self.flex_problems.clone(),
            end_ports: self.end_ports.clone(),
            box_edges: self.box_edges.clone(),
            extruded_boxes: self.extruded_boxes.clone(),
            extruded_sides: Arc::clone(&self.extruded_sides),
            cavities: self.cavities.clone(),
            silhouettes: self.silhouettes.clone(),
            box_booleans: self.box_booleans.clone(),
            box_rooms: self.box_rooms.clone(),
            rooms: Arc::clone(&self.rooms),
            free_edge_curves: self.free_edge_curves.clone(),
            free_edge_copies: self.free_edge_copies.clone(),
            copies_by_size: self.copies_by_size.clone(),
            counts_solids: self.counts_solids.clone(),
            fuses_regions: self.fuses_regions.clone(),
            openings: self.openings.clone(),
            filled: self.filled.clone(),
            extrude_fail_starts: self.extrude_fail_starts.clone(),
            adopts_bounds: self.adopts_bounds.clone(),
            reads_bounds: self.reads_bounds.clone(),
            written_bounds: self.written_bounds.clone(),
            data_holds_bounds: self.data_holds_bounds.clone(),
            validity_problems: self.validity_problems.clone(),
            boundary_left_out: self.boundary_left_out.clone(),
            box_edge_curves: self.box_edge_curves.clone(),
            stored_curves: self.stored_curves.clone(),
            stored_surfaces: self.stored_surfaces.clone(),
            listed_surfaces: self.listed_surfaces.clone(),
            curve_points: self.curve_points.clone(),
            face_outlines: self.face_outlines.clone(),
            box_face_outlines: self.box_face_outlines.clone(),
            tangent_edge_chains: self.tangent_edge_chains.clone(),
            sheets_hold_no_solids: self.sheets_hold_no_solids.clone(),
            square_tube_walls: self.square_tube_walls.clone(),
            square_tube_inner_reversed: self.square_tube_inner_reversed.clone(),
            renamed_faces: self.renamed_faces.clone(),
            measures_edge_lengths: self.measures_edge_lengths.clone(),
            nearest_points: self.nearest_points.clone(),
            shape_face_meshes: self.shape_face_meshes.clone(),
            taper_takes_whole_face: self.taper_takes_whole_face.clone(),
            split_keys: self.split_keys.clone(),
            replaces_faces: self.replaces_faces.clone(),
            swept_bounds: self.swept_bounds.clone(),
            replace_loses: self.replace_loses.clone(),
            replays: self.replays,
            fingerprints: self.fingerprints.clone(),
            edge_points: self.edge_points,
            face_listing: self.face_listing,
            skew: self.skew,
            alike: self.alike,
            lists_new_faces: self.lists_new_faces,
            skew_fillets: self.skew_fillets,
            noisy_fillets: self.noisy_fillets,
            fillet_takes: self.fillet_takes,
            fillet_noise: self.fillet_noise,
            fillet_off: self.fillet_off,
            change_slack: self.change_slack,
            join_adds: self.join_adds,
            skew_joins: self.skew_joins,
            edges_bound: self.edges_bound,
            fillets: self.fillets.clone(),
            slow: self.slow,
            began: Arc::clone(&self.began),
            stopped: Arc::clone(&self.stopped),
            directed: self.directed,
            rigid: self.rigid,
            invalid: self.invalid,
            probes: Arc::clone(&self.probes),
            facing_back: self.facing_back.clone(),
            bores: self.bores,
            bores_block: self.bores_block,
            fonts: self.fonts,
            prism_volumes: self.prism_volumes,
            hollows: self.hollows.clone(),
            bent_sheets: self.bent_sheets,
            names_faces: self.names_faces.clone(),
            unnamed_faces: self.unnamed_faces.clone(),
            face_reads: Arc::clone(&self.face_reads),
            box_interferences: self.box_interferences.clone(),
            uncomputed_overlaps: self.uncomputed_overlaps.clone(),
            cancel_after_measures: self.cancel_after_measures.clone(),
            ..MockKernel::default()
        })
    }

    // Fillets repeated on a pattern's copies (mitcad#105).
    fn edge_middles(
        &self,
        shape: &MockShape,
    ) -> Result<Vec<mitcad_model_base::kernel::EdgeMiddle>, KernelError> {
        self.offered("edge_middles", "edge listing")?;
        if self.replays {
            if !self.edge_points {
                return Err(KernelError::Unsupported("edge middles"));
            }
            return Ok(Self::replay_edge_middles(shape));
        }
        let middles = self.middles.borrow();
        Ok(shape
            .edges
            .iter()
            .filter_map(|(a, b)| {
                let name = EdgeName::new(a.clone(), b.clone()).to_string();
                middles
                    .get(&name)
                    .map(|point| mitcad_model_base::kernel::EdgeMiddle {
                        name,
                        point: *point,
                        tangent: [0.0, 1.0, 0.0],
                        length: 1.0,
                    })
            })
            .collect())
    }

    // The faces a run of features made, copied by a pattern.
    //
    // The faces `after` has and `before` lacks are one added solid (with
    // `after`'s bounds); the faces `before` has and `after` lacks one
    // removed solid. The mock never has "material", only faces.
    fn feature_changes(
        &self,
        before: &MockShape,
        after: &MockShape,
    ) -> Result<mitcad_model_base::kernel::FeatureChanges<MockShape>, KernelError> {
        self.offered("feature_changes", "the faces of features")?;
        self.call("feature_changes")?;
        let piece = |label: &str, from: &MockShape, lacking: &MockShape| {
            let faces: Vec<FaceName> = from
                .faces
                .iter()
                .filter(|f| !lacking.faces.contains(f))
                .cloned()
                .collect();
            (!faces.is_empty()).then(|| MockShape {
                history: format!("{label}({},{})", from.history, lacking.history),
                edges: from
                    .edges
                    .iter()
                    .filter(|(a, b)| faces.contains(a) && faces.contains(b))
                    .cloned()
                    .collect(),
                faces,
                bounds: from.bounds,
                parts: Vec::new(),
                prisms: Vec::new(),
            })
        };
        Ok(mitcad_model_base::kernel::FeatureChanges {
            added: piece("added", after, before)
                .into_iter()
                .map(|solid| mitcad_model_base::kernel::AddedMaterial {
                    seam: Some(MockShape {
                        history: format!("seam({})", solid.history),
                        faces: Vec::new(),
                        edges: Vec::new(),
                        bounds: solid.bounds,
                        parts: Vec::new(),
                        prisms: Vec::new(),
                    }),
                    solid,
                })
                .collect(),
            removed: piece("removed", before, after).into_iter().collect(),
        })
    }

    /// Copies stand on the body, except those whose index is in
    /// `unsupported` (counted over the copies of one call).
    fn supported_copies(
        &self,
        _body: &MockShape,
        copies: &[(&MockShape, Option<&MockShape>)],
    ) -> Result<Vec<Option<MockShape>>, KernelError> {
        self.offered("supported_copies", "copies standing on a body")?;
        self.call("supported_copies")?;
        let unsupported = self.unsupported.borrow();
        Ok(copies
            .iter()
            .enumerate()
            .map(|(i, (solid, _))| (!unsupported.contains(&i)).then(|| (*solid).clone()))
            .collect())
    }

    /// Counted; the mock's copies split no face, so nothing is joined.
    fn join_copied_pieces(
        &self,
        _body: &MockShape,
        _tools: &[&MockShape],
    ) -> Result<Option<MockShape>, KernelError> {
        self.offered("join_copied_pieces", "pieces of copied faces")?;
        self.call("join_copied_pieces")?;
        Ok(None)
    }

    /// The shape [`Kernel::import_brep`] reads from the shape's data,
    /// counted as "adopt" (fails when `fail` has "adopt").
    fn adopt_shape(
        &self,
        feature: FeatureUid,
        shape: &MockShape,
        first_face: u32,
    ) -> Result<(MockShape, u32), KernelError> {
        self.offered("adopt_shape", "adopted bodies")?;
        self.call("adopt")?;
        let (mut adopted, faces) = read_mock_brep(feature, &self.brep_data(shape)?, first_face)?;
        if self.adopts_bounds.get() {
            adopted.bounds = shape.bounds;
        }
        Ok((adopted, faces))
    }

    // Bodies from their boundaries and from triangles (mitcad#273): a body
    // of a face per boundary face in the box of the vertices (a sheet when
    // a shell has fewer than four faces, which closes none).
    fn boundary_body(
        &self,
        body: &mitcad_model_base::boundary::BoundaryBody,
    ) -> Result<(MockShape, mitcad_model_base::boundary::BoundaryReport), KernelError> {
        self.offered("boundary_body", "bodies from boundaries")?;
        self.call("boundary_body")?;
        body.check().map_err(KernelError::Failed)?;
        if body.faces.is_empty() {
            return Err(KernelError::failed("a boundary without faces"));
        }
        let solid = body.shells.iter().all(|s| s.len() >= 4);
        let mut shape = MockShape::imported(
            if solid { "boundary" } else { "boundary,sheet" },
            body.faces.len(),
        );
        shape.bounds = points_box(&body.vertices);
        let (left_out, messages) = self.boundary_left_out.borrow().clone().unwrap_or_default();
        let report = mitcad_model_base::boundary::BoundaryReport {
            solid,
            valid: true,
            faces: body.faces.len(),
            left_out,
            messages,
        };
        Ok((shape, report))
    }

    fn triangle_body(
        &self,
        points: &[[f64; 3]],
        triangles: &[[u32; 3]],
    ) -> Result<MockShape, KernelError> {
        self.offered("triangle_body", "mesh bodies from triangles")?;
        self.call("triangle_body")?;
        if triangles.is_empty()
            || triangles
                .iter()
                .flatten()
                .any(|i| *i as usize >= points.len())
        {
            return Err(KernelError::failed(
                "no triangles, or an index out of range",
            ));
        }
        let mut shape = MockShape::imported("mesh", 1);
        shape.bounds = points_box(points);
        Ok(shape)
    }

    /// As `triangle_body` (counted as that too), and counted as
    /// "textured_triangle_body"; refused
    /// when `uvs` is not one per point (mitcad#1862). Its history is
    /// "mesh textured", so that `face_meshes` gives it texture coordinates
    /// (mitcad#1874).
    fn textured_triangle_body(
        &self,
        points: &[[f64; 3]],
        triangles: &[[u32; 3]],
        uvs: &[[f64; 2]],
    ) -> Result<MockShape, KernelError> {
        self.offered(
            "textured_triangle_body",
            "mesh bodies with texture coordinates",
        )?;
        self.call("textured_triangle_body")?;
        if uvs.len() != points.len() || uvs.iter().flatten().any(|v| !v.is_finite()) {
            return Err(KernelError::failed("texture coordinates not one per point"));
        }
        let mut shape = self.triangle_body(points, triangles)?;
        shape.history = "mesh textured".to_owned();
        Ok(shape)
    }

    /// By bounding boxes, counted as "tool_contacts" per body asked about:
    /// boxes apart are apart, boxes that overlap in a volume with the
    /// tool's centre inside the body's are inside, others touch.
    fn tool_contacts(
        &self,
        tool: &MockShape,
        bodies: &[&MockShape],
    ) -> Result<Vec<mitcad_model_base::kernel::ToolContact>, KernelError> {
        self.offered("tool_contacts", "tool contacts")?;
        use mitcad_model_base::kernel::ToolContact;
        let tool_box = tool
            .bounds
            .ok_or_else(|| KernelError::failed("a tool without bounds"))?;
        let mut contacts = Vec::new();
        for body in bodies {
            self.call("tool_contacts")?;
            let Some(b) = body.bounds else {
                contacts.push(ToolContact::Apart);
                continue;
            };
            let overlap: [f64; 3] = std::array::from_fn(|i| {
                tool_box.max[i].min(b.max[i]) - tool_box.min[i].max(b.min[i])
            });
            let centre: [f64; 3] =
                std::array::from_fn(|i| (tool_box.min[i] + tool_box.max[i]) / 2.0);
            contacts.push(if overlap.iter().any(|o| *o < -1e-9) {
                ToolContact::Apart
            } else if overlap.iter().all(|o| *o > 1e-9)
                && (0..3).all(|i| b.min[i] < centre[i] && centre[i] < b.max[i])
            {
                ToolContact::Inside
            } else {
                ToolContact::Touches
            });
        }
        Ok(contacts)
    }

    /// [`MockKernel::boolean`]'s join, counted as "join_within" too; the
    /// tolerance goes to `specs` ("join within <mm>").
    fn join_within(
        &self,
        targets: &[&MockShape],
        tool: &MockShape,
        tolerance: f64,
    ) -> Result<BooleanOutput<MockShape>, KernelError> {
        self.offered("join_within", "joins within a tolerance")?;
        self.specs
            .borrow_mut()
            .push(format!("join within {tolerance}"));
        self.call("join_within")?;
        self.boolean(BooleanOp::Join, targets, tool)
    }

    /// [`MockKernel::boolean`]'s cut, counted as "cut_within" too; the
    /// tolerance goes to `specs` ("cut within <mm>").
    fn cut_within(
        &self,
        targets: &[&MockShape],
        tool: &MockShape,
        tolerance: f64,
    ) -> Result<BooleanOutput<MockShape>, KernelError> {
        self.offered("cut_within", "cuts within a tolerance")?;
        self.specs
            .borrow_mut()
            .push(format!("cut within {tolerance}"));
        self.call("cut_within")?;
        self.boolean(BooleanOp::Cut, targets, tool)
    }

    /// [`MockKernel::boolean`]'s cut of each target alone (counted as a
    /// "cut" each), counted as "cut_at_once" too; the first that fails
    /// fails it.
    fn cut_at_once(
        &self,
        targets: &[&MockShape],
        tool: &MockShape,
    ) -> Result<BooleanOutput<MockShape>, KernelError> {
        self.offered("cut_at_once", "cuts of several bodies at once")?;
        self.call("cut_at_once")?;
        let mut all = BooleanOutput {
            pieces: Vec::new(),
            touched: Vec::new(),
        };
        for (i, target) in targets.iter().enumerate() {
            let alone = self.boolean(BooleanOp::Cut, &[*target], tool)?;
            all.touched.push(alone.touched.first() == Some(&true));
            all.pieces
                .extend(alone.pieces.into_iter().map(|piece| BooleanPiece {
                    shape: piece.shape,
                    sources: vec![i],
                }));
        }
        Ok(all)
    }

    /// Renames the faces (and the faces of the edges) as the OCCT facade
    /// does; the prefix `F7:part` wraps a name n as `F7:part(n)`.
    fn rename_faces(
        &self,
        shape: &MockShape,
        prefix: &str,
        renames: &[(FaceName, FaceName)],
    ) -> Result<MockShape, KernelError> {
        self.offered("rename_faces", "renaming faces")?;
        self.call("rename_faces")?;
        let wrap = if prefix.is_empty() {
            None
        } else {
            let (feature, role) = prefix
                .split_once(':')
                .ok_or_else(|| KernelError::failed(format!("invalid prefix {prefix}")))?;
            let feature: FeatureUid = feature
                .parse()
                .map_err(|_| KernelError::failed(format!("invalid prefix {prefix}")))?;
            Some((feature, role.to_owned()))
        };
        Ok(renamed(shape, &wrap, renames))
    }

    /// Where the plane cuts the shape's bounds (a box): a line per side of
    /// the polygon, each on the face asked for; for all faces (Intersect of
    /// a whole body, mitcad#736) side k on the shape's face k (round its
    /// faces), as the faces' own sections would hold them.
    fn section_curves(
        &self,
        shape: &MockShape,
        face: Option<&FaceName>,
        plane: &mitcad_model_base::datum::DatumPlane,
    ) -> Result<Vec<mitcad_model_base::kernel::SectionCurve>, KernelError> {
        self.offered("section_curves", "section curves")?;
        self.call("section_curves")?;
        let (Some(bounds), true) = (shape.bounds, face.is_none_or(|f| shape.has_face(f))) else {
            return Ok(Vec::new());
        };
        use mitcad_vec3::{dot, sub};
        let normal = plane.normal();
        let corners: Vec<[f64; 3]> = bounds.corners().collect();
        let mut points: Vec<[f64; 3]> = Vec::new();
        // The box's edges join corners whose indices differ in one bit.
        for i in 0..8 {
            for axis in 0..3 {
                let j = i | (1 << axis);
                if j == i {
                    continue;
                }
                let (p, q) = (corners[i], corners[j]);
                let (dp, dq) = (
                    dot(sub(p, plane.origin), normal),
                    dot(sub(q, plane.origin), normal),
                );
                if (dp > 0.0 && dq > 0.0) || (dp < 0.0 && dq < 0.0) || dp == dq {
                    continue;
                }
                let t = dp / (dp - dq);
                let at: [f64; 3] = std::array::from_fn(|k| p[k] + t * (q[k] - p[k]));
                if !points
                    .iter()
                    .any(|o| sub(*o, at).iter().all(|d| d.abs() < 1e-9))
                {
                    points.push(at);
                }
            }
        }
        if points.len() < 3 {
            return Ok(Vec::new());
        }
        // Round the polygon's middle, in the plane's coordinates.
        let n = points.len() as f64;
        let middle: [f64; 3] =
            std::array::from_fn(|k| points.iter().map(|p| p[k]).sum::<f64>() / n);
        let angle = |p: &[f64; 3]| {
            let d = sub(*p, middle);
            dot(d, plane.y_axis).atan2(dot(d, plane.x_axis))
        };
        points.sort_by(|a, b| angle(a).total_cmp(&angle(b)));
        let faces = |k: usize| -> Vec<FaceName> {
            match face {
                Some(face) => vec![face.clone()],
                None if shape.faces.is_empty() => Vec::new(),
                None => vec![shape.faces[k % shape.faces.len()].clone()],
            }
        };
        Ok((0..points.len())
            .map(|k| mitcad_model_base::kernel::SectionCurve {
                curve: mitcad_model_base::kernel::Curve3::Line {
                    start: points[k],
                    end: points[(k + 1) % points.len()],
                },
                faces: faces(k),
            })
            .collect())
    }

    /// When [`MockKernel::sections`]: the polygon where the plane cuts the
    /// bounds (`section_curves` of the whole shape, counted as that call
    /// too), its sides as the edges and its inside as one face; the curves
    /// and faces are empty shapes.
    fn section(
        &self,
        shape: &MockShape,
        plane: &mitcad_model_base::datum::DatumPlane,
    ) -> Result<mitcad_model_base::analysis::Section<MockShape>, KernelError> {
        self.offered("section", "sections")?;
        if !self.sections.get() {
            return Err(KernelError::Unsupported("sections"));
        }
        self.call("section")?;
        use mitcad_vec3::{cross, dot, norm, sub};
        let curves = self.section_curves(shape, None, plane)?;
        let points: Vec<[f64; 3]> = curves
            .iter()
            .filter_map(|c| match c.curve {
                mitcad_model_base::kernel::Curve3::Line { start, .. } => Some(start),
                _ => None,
            })
            .collect();
        let length: f64 = curves
            .iter()
            .map(|c| match c.curve {
                mitcad_model_base::kernel::Curve3::Line { start, end } => norm(sub(end, start)),
                _ => 0.0,
            })
            .sum();
        // The polygon is convex and its corners go round it in order.
        let area = points
            .iter()
            .enumerate()
            .map(|(k, p)| {
                let q = points[(k + 1) % points.len()];
                dot(cross(sub(*p, points[0]), sub(q, points[0])), plane.normal())
            })
            .sum::<f64>()
            .abs()
            / 2.0;
        let empty = || MockShape {
            history: "section".to_owned(),
            faces: Vec::new(),
            edges: Vec::new(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        };
        Ok(mitcad_model_base::analysis::Section {
            curves: empty(),
            faces: empty(),
            edge_count: curves.len(),
            face_count: usize::from(!curves.is_empty()),
            length,
            area,
            hole_count: 0,
        })
    }

    // Unions within a tolerance (mitcad#397).

    /// [`MockKernel::unite`], counted as "unite_within" too; the tolerance
    /// goes to `specs` ("unite within <mm>").
    fn unite_within(
        &self,
        shapes: &[&MockShape],
        tolerance: f64,
    ) -> Result<MockShape, KernelError> {
        self.offered("unite_within", "unions within a tolerance")?;
        self.specs
            .borrow_mut()
            .push(format!("unite within {tolerance}"));
        self.call("unite_within")?;
        self.unite(shapes)
    }

    // Contact sets (mitcad#454).

    /// The common volume of the placed bounding boxes (the boxes around
    /// their moved corners), counted as "overlap_volumes" per pair: boxes
    /// that overlap by `tolerance` or less along an axis only touch.
    fn overlap_volumes(
        &self,
        pairs: &[mitcad_model_base::kernel::PlacedPair<'_, MockShape>],
        tolerance: f64,
    ) -> Result<Vec<f64>, KernelError> {
        self.offered("overlap_volumes", "contact between moving bodies")?;
        let placed = |s: &MockShape, t: &Transform| -> Option<BoundingBox> {
            let b = s.bounds?;
            let mut min = [f64::INFINITY; 3];
            let mut max = [f64::NEG_INFINITY; 3];
            for corner in b.corners() {
                let p = t.apply_point(corner);
                for i in 0..3 {
                    min[i] = min[i].min(p[i]);
                    max[i] = max[i].max(p[i]);
                }
            }
            Some(BoundingBox { min, max })
        };
        let mut volumes = Vec::with_capacity(pairs.len());
        for pair in pairs {
            self.call("overlap_volumes")?;
            if self.clear_overlaps.get() {
                volumes.push(0.0);
                continue;
            }
            let (Some(a), Some(b)) = (
                placed(pair.a, &pair.a_placement),
                placed(pair.b, &pair.b_placement),
            ) else {
                volumes.push(0.0);
                continue;
            };
            let overlap: [f64; 3] =
                std::array::from_fn(|i| a.max[i].min(b.max[i]) - a.min[i].max(b.min[i]));
            volumes.push(if overlap.iter().all(|o| *o > tolerance) {
                overlap.iter().product()
            } else {
                0.0
            });
        }
        Ok(volumes)
    }

    /// With `box_interferences`: the pairs whose bounding boxes overlap by
    /// more than `min_volume`
    /// (boxes that overlap by 0.01 or less along an axis only touch), the
    /// overlap as a box (the gravity tool's tests, mitcad#1713); the pairs
    /// of `uncomputed_overlaps` as not computed.
    fn interference_check(
        &self,
        bodies: &[&MockShape],
        min_volume: f64,
    ) -> Result<mitcad_model_base::analysis::InterferenceCheck<MockShape>, KernelError> {
        self.offered("interference_check", "interference")?;
        if !self.box_interferences.get() {
            return Err(KernelError::Unsupported("interference"));
        }
        self.call("interferences")?;
        let mut found = Vec::new();
        let mut uncomputed = Vec::new();
        for (i, a) in bodies.iter().enumerate() {
            for (j, b) in bodies.iter().enumerate().skip(i + 1) {
                if self.uncomputed_overlaps.borrow().contains(&(i, j)) {
                    uncomputed.push((i, j));
                    continue;
                }
                let (Some(a), Some(b)) = (a.bounds, b.bounds) else {
                    continue;
                };
                let min: [f64; 3] = std::array::from_fn(|k| a.min[k].max(b.min[k]));
                let max: [f64; 3] = std::array::from_fn(|k| a.max[k].min(b.max[k]));
                if (0..3).any(|k| max[k] - min[k] <= 0.01) {
                    continue;
                }
                let volume: f64 = (0..3).map(|k| max[k] - min[k]).product();
                if volume > min_volume {
                    found.push(mitcad_model_base::analysis::Interference {
                        first: i,
                        second: j,
                        volume,
                        shape: MockShape {
                            history: format!("common({i},{j})"),
                            faces: Vec::new(),
                            edges: Vec::new(),
                            bounds: Some(BoundingBox { min, max }),
                            parts: Vec::new(),
                            prisms: Vec::new(),
                        },
                    });
                }
            }
        }
        Ok(mitcad_model_base::analysis::InterferenceCheck {
            pairs: found,
            uncomputed,
        })
    }

    /// With `box_interferences`: each point's distance from the sides of
    /// the two bodies' boxes, inside them and outside (mitcad#7242).
    fn distances_from_both(
        &self,
        a: &MockShape,
        b: &MockShape,
        points: &[[f64; 3]],
    ) -> Result<Vec<[f64; 2]>, KernelError> {
        self.offered("distances_from_both", "distances to faces")?;
        if !self.box_interferences.get() {
            return Err(KernelError::Unsupported("distances to faces"));
        }
        let no_bounds = || KernelError::failed("no bounds");
        let boxes = [
            a.bounds.ok_or_else(no_bounds)?,
            b.bounds.ok_or_else(no_bounds)?,
        ];
        let from = |b: &BoundingBox, p: &[f64; 3]| {
            let past = (0..3)
                .map(|i| (b.min[i] - p[i]).max(p[i] - b.max[i]).max(0.0).powi(2))
                .sum::<f64>()
                .sqrt();
            if past > 0.0 {
                return past;
            }
            (0..3)
                .map(|i| (p[i] - b.min[i]).min(b.max[i] - p[i]))
                .fold(f64::INFINITY, f64::min)
        };
        Ok(points
            .iter()
            .map(|p| std::array::from_fn(|i| from(&boxes[i], p)))
            .collect())
    }

    // Emboss (mitcad#458).

    /// The profiles' prism one unit along the sketch normal, faces named
    /// as the wrapped tool's, with the history `wrap(<feature>:<radius>..
    /// <to_radius>)`; the spec described in `specs` (with ` taper <t>` when
    /// the walls are tapered, mitcad#1547).
    fn wrapped_emboss(
        &self,
        spec: &mitcad_model_base::kernel::EmbossWrapSpec<'_>,
    ) -> Result<MockShape, KernelError> {
        self.offered("wrapped_emboss", "profiles wrapped onto cylinders")?;
        self.call("wrapped_emboss")?;
        let axis = |v: [f64; 3]| v.map(number).join(" ");
        self.specs.borrow_mut().push(format!(
            "wrap {} about {} along {} radius {} to {}{}",
            spec.feature,
            axis(spec.axis.origin),
            axis(spec.axis.direction),
            number(spec.radius),
            number(spec.to_radius),
            taper_text(spec.taper)
        ));
        let mut shape = self.extrude(&ExtrudeSpec {
            feature: spec.feature,
            frame: spec.frame,
            regions: spec.regions,
            direction: spec.frame.normal(),
            start: 0.0,
            end: 1.0,
        })?;
        shape.history = format!(
            "wrap({}:{}..{})",
            spec.feature,
            number(spec.radius),
            number(spec.to_radius)
        );
        for part in &mut shape.parts {
            part.history = shape.history.clone();
        }
        Ok(shape)
    }

    // Thin extrusions along sketch curves (mitcad#463).

    /// The extrusion's line in `specs` with the chains (`; chains c1>c2
    /// open from [0, 0, 0] | c3 closed`), counted as "extrude_curves"; the
    /// faces the OCCT kernel names, the bounds of the chains' ends and the
    /// first side's distance along the direction.
    fn extrude_curves(
        &self,
        spec: &ExtrudeFeatureSpec<'_, MockShape>,
        chains: &[Vec<PathCurve>],
    ) -> Result<MockShape, KernelError> {
        self.offered("extrude_curves", "thin extrusions along sketch curves")?;
        self.call("extrude_curves")?;
        let closed = |chain: &[PathCurve]| mitcad_model_base::curves::is_closed(chain);
        let described: Vec<String> = chains
            .iter()
            .map(|chain| {
                let names: Vec<&str> = chain.iter().map(|p| p.name.as_str()).collect();
                match mitcad_model_base::curves::curve_ends(&chain[0].curve) {
                    Some((start, _)) if !closed(chain) => format!(
                        "{} open from [{}]",
                        names.join(">"),
                        start.map(|v| number(round(v))).join(", ")
                    ),
                    _ => format!("{} closed", names.join(">")),
                }
            })
            .collect();
        self.specs.borrow_mut().push(format!(
            "{}; chains {}",
            describe_extrude(spec),
            described.join(" | ")
        ));
        let key = |name: &str| {
            SegmentKey::closed(
                mitcad_model_base::ids::EntityUid::parse_curve(name)
                    .unwrap_or(mitcad_model_base::ids::EntityUid(0)),
            )
        };
        let mut faces = Vec::new();
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for chain in chains {
            for piece in chain {
                for role in ["outer", "inner"] {
                    faces.push(FaceName::new(
                        spec.feature,
                        role,
                        Some(RoleKey::Segment(key(&piece.name))),
                    ));
                }
                if let Some((a, b)) = mitcad_model_base::curves::curve_ends(&piece.curve) {
                    for p in [a, b] {
                        for i in 0..3 {
                            min[i] = min[i].min(p[i]);
                            max[i] = max[i].max(p[i]);
                        }
                    }
                }
            }
            if !closed(chain) {
                let first = &chain[0].name;
                let last = &chain[chain.len() - 1].name;
                faces.push(FaceName::new(
                    spec.feature,
                    "tip0",
                    Some(RoleKey::Segment(key(first))),
                ));
                faces.push(FaceName::new(
                    spec.feature,
                    "tip1",
                    Some(RoleKey::Segment(key(last))),
                ));
            }
            let region =
                mitcad_model_base::topo::RegionKey::new(chain.iter().map(|p| key(&p.name)))
                    .expect("curves");
            faces.push(FaceName::start(spec.feature, region.clone()));
            faces.push(FaceName::end(spec.feature, region));
        }
        let length = match spec.side1.end {
            SideEnd::Distance(d) => d,
            SideEnd::Target(_) | SideEnd::Mirrored => 10.0,
        };
        let far: [f64; 3] = std::array::from_fn(|i| spec.direction[i] * length);
        let bounds = (min[0] <= max[0]).then(|| BoundingBox {
            min: std::array::from_fn(|i| min[i] + far[i].min(0.0)),
            max: std::array::from_fn(|i| max[i] + far[i].max(0.0)),
        });
        Ok(MockShape {
            history: format!("thin_curves({})", spec.feature),
            faces,
            edges: Vec::new(),
            bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    // Boundary Fill (mitcad#457).

    /// Cells by the tools' bounding boxes, counted as "boundary_cells" per
    /// call: a tool holds a point inside its box (a point on a box's side
    /// fails, as one on a tool's boundary does); the cell's box is the box
    /// common to the tools that hold its point, its faces theirs and those
    /// of the other tools whose boxes reach into it, its history
    /// `cell(<the holders' histories>|<the others' that reach it>)`.
    fn boundary_cells(
        &self,
        tools: &[&MockShape],
        points: &[mitcad_model_base::datum::Vec3],
    ) -> Result<Vec<mitcad_model_base::kernel::BoundaryCell<MockShape>>, KernelError> {
        self.offered("boundary_cells", "boundary fill")?;
        self.call("boundary_cells")?;
        let mut cells = Vec::with_capacity(points.len());
        for p in points {
            let at = format!("({}, {}, {})", number(p[0]), number(p[1]), number(p[2]));
            let mut holders = Vec::new();
            for (i, tool) in tools.iter().enumerate() {
                let Some(b) = tool.bounds else {
                    continue;
                };
                if (0..3).all(|k| p[k] > b.min[k] && p[k] < b.max[k]) {
                    holders.push(i);
                } else if (0..3).all(|k| p[k] >= b.min[k] && p[k] <= b.max[k]) {
                    return Err(KernelError::failed(format!(
                        "the point {at} lies on the boundary of tool {}",
                        i + 1
                    )));
                }
            }
            let Some(bounds) = holders
                .iter()
                .filter_map(|i| tools[*i].bounds)
                .reduce(|a, b| BoundingBox {
                    min: std::array::from_fn(|k| a.min[k].max(b.min[k])),
                    max: std::array::from_fn(|k| a.max[k].min(b.max[k])),
                })
            else {
                return Err(KernelError::failed(format!(
                    "the point {at} is inside no tool body: no enclosed cell there"
                )));
            };
            let reaching: Vec<usize> = (0..tools.len())
                .filter(|i| {
                    !holders.contains(i)
                        && tools[*i].bounds.is_some_and(|b| {
                            (0..3).all(|k| b.min[k] < bounds.max[k] && b.max[k] > bounds.min[k])
                        })
                })
                .collect();
            let histories = |indices: &[usize]| {
                indices
                    .iter()
                    .map(|i| tools[*i].history.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            };
            let history = format!(
                "cell({}|{})",
                histories(holders.as_slice()),
                histories(reaching.as_slice())
            );
            let inputs: Vec<&MockShape> =
                holders.iter().chain(&reaching).map(|i| tools[*i]).collect();
            let mut shape = MockShape::merged(history, &inputs, &[]);
            shape.bounds = Some(bounds);
            cells.push(mitcad_model_base::kernel::BoundaryCell { shape, holders });
        }
        Ok(cells)
    }

    /// Boundary Fill with surfaces and planes (mitcad#2149), worked out on
    /// the axes alone: each axis has walls at values, a surface body flat
    /// across the axis (its box without thickness along it) at its place,
    /// a solid at both ends of its box, a plane square to the axis at its
    /// origin (other planes are left out). The closed regions are the
    /// boxes between neighbouring walls on all three axes, in the order x,
    /// then y, then z, each with its middle as its point; its faces are the
    /// tools' and `<feature>:plane<i>`, its history
    /// `region(<the tools' histories>|<planes>)`. A point on a wall lies on
    /// a face; one without a wall on both sides on some axis is in an open
    /// region, its gap the point moved to the end of the tools' boxes on
    /// that side. No region at all with few tools:
    /// [`MockKernel::open_until`].
    fn boundary_regions(
        &self,
        feature: FeatureUid,
        tools: &[&MockShape],
        planes: &[mitcad_model_base::datum::DatumPlane],
        points: &[mitcad_model_base::datum::Vec3],
    ) -> Result<mitcad_model_base::kernel::BoundaryRegions<MockShape>, KernelError> {
        self.offered("boundary_regions", "boundary fill with surfaces and planes")?;
        use mitcad_model_base::kernel::{BoundaryPlace, BoundaryRegion, BoundaryRegions};
        self.call("boundary_regions")?;
        const FLAT: f64 = 1e-9;
        let mut walls: [Vec<f64>; 3] = Default::default();
        let mut span: Option<BoundingBox> = None;
        for tool in tools {
            let Some(b) = tool.bounds else {
                continue;
            };
            span = Some(span.map_or(b, |s| s.union(&b)));
            let sheet = tool.history.contains(",sheet");
            for (k, axis) in walls.iter_mut().enumerate() {
                if !sheet {
                    axis.push(b.min[k]);
                    axis.push(b.max[k]);
                } else if b.max[k] - b.min[k] < FLAT {
                    axis.push(b.min[k]);
                }
            }
        }
        for plane in planes {
            let n = plane.normal();
            for (k, axis) in walls.iter_mut().enumerate() {
                if (n[k].abs() - 1.0).abs() < FLAT {
                    axis.push(plane.origin[k]);
                }
            }
        }
        for axis in &mut walls {
            axis.sort_by(f64::total_cmp);
            axis.dedup_by(|a, b| (*a - *b).abs() < FLAT);
        }
        let mut faces: Vec<FaceName> = tools.iter().flat_map(|t| t.faces.clone()).collect();
        for i in 0..planes.len() {
            faces.push(FaceName::new(feature, &format!("plane{}", i + 1), None));
        }
        let histories: Vec<&str> = tools.iter().map(|t| t.history.as_str()).collect();
        let history = format!("region({}|{})", histories.join(","), planes.len());
        let gaps = [
            walls[0].len().saturating_sub(1),
            walls[1].len().saturating_sub(1),
            walls[2].len().saturating_sub(1),
        ];
        let mut regions = Vec::new();
        let open = tools.len() <= self.open_until.get();
        for ix in 0..if open { 0 } else { gaps[0] } {
            for iy in 0..gaps[1] {
                for iz in 0..gaps[2] {
                    let at = [ix, iy, iz];
                    let min: [f64; 3] = std::array::from_fn(|k| walls[k][at[k]]);
                    let max: [f64; 3] = std::array::from_fn(|k| walls[k][at[k] + 1]);
                    let point = std::array::from_fn(|k| (min[k] + max[k]) / 2.0);
                    regions.push(BoundaryRegion {
                        shape: MockShape {
                            history: history.clone(),
                            faces: faces.clone(),
                            edges: Vec::new(),
                            bounds: Some(BoundingBox { min, max }),
                            parts: Vec::new(),
                            prisms: Vec::new(),
                        },
                        point,
                    });
                }
            }
        }
        let mut places = Vec::with_capacity(points.len());
        for p in points {
            let mut index = [0usize; 3];
            let mut place = None;
            for k in 0..3 {
                let axis = &walls[k];
                if axis.iter().any(|w| (p[k] - w).abs() < FLAT) {
                    place = Some(BoundaryPlace::OnFace);
                    break;
                }
                let below = axis.iter().filter(|w| **w < p[k]).count();
                if below == 0 || below == axis.len() {
                    let mut end = *p;
                    if let Some(s) = span {
                        end[k] = if below == 0 { s.min[k] } else { s.max[k] };
                    }
                    place = Some(BoundaryPlace::Open { gap: vec![end] });
                    break;
                }
                index[k] = below - 1;
            }
            places.push(place.unwrap_or(BoundaryPlace::Region(
                (index[0] * gaps[1] + index[1]) * gaps[2] + index[2],
            )));
        }
        Ok(BoundaryRegions { regions, places })
    }

    // Patch, Stitch and Thicken (mitcad#456). Surface bodies are shapes
    // whose history holds ",sheet" (`body_kind`); a stitch closes into a
    // solid only when `stitch_closes` is set. Each call is described in
    // `specs`.

    /// A sheet of one face `<feature>:patch(<region>)` per region, as flat
    /// as its region.
    fn patch_regions(
        &self,
        feature: FeatureUid,
        frame: &mitcad_model_base::profile::SketchFrame,
        regions: &[mitcad_model_base::profile::ProfileRegion],
    ) -> Result<Vec<MockShape>, KernelError> {
        self.offered("patch_regions", "patches of sketch regions")?;
        self.call("patch_regions")?;
        let mut patches = Vec::new();
        for region in regions {
            let (min, max) = region.bounds();
            let corners: Vec<[f64; 3]> = [
                [min[0], min[1]],
                [max[0], min[1]],
                [min[0], max[1]],
                [max[0], max[1]],
            ]
            .iter()
            .map(|p| frame.point(*p))
            .collect();
            self.specs
                .borrow_mut()
                .push(format!("patch_regions({feature}:{})", region.key));
            patches.push(MockShape {
                history: format!("patch({feature}:{},sheet)", region.key),
                faces: vec![FaceName::new(
                    feature,
                    "patch",
                    Some(RoleKey::Region(region.key.clone())),
                )],
                edges: Vec::new(),
                bounds: points_box(&corners),
                parts: Vec::new(),
                prisms: Vec::new(),
            });
        }
        Ok(patches)
    }

    /// One closed opening per face of a surface body, in face order; none
    /// of a solid.
    fn open_boundaries(
        &self,
        shape: &MockShape,
    ) -> Result<Vec<mitcad_model_base::surfaces::OpenBoundary>, KernelError> {
        self.offered("open_boundaries", "open boundaries")?;
        self.call("open_boundaries")?;
        if self.body_kind(shape)? != BodyKind::Sheet {
            return Ok(Vec::new());
        }
        Ok(shape
            .faces
            .iter()
            .map(|face| mitcad_model_base::surfaces::OpenBoundary {
                faces: vec![face.clone()],
                points: Vec::new(),
                closed: true,
            })
            .collect())
    }

    /// Curves of free edges (mitcad#2395): `free_edge_curves` of the open
    /// boundary at the index, each bounding its face; none when the opening
    /// names faces without it; with points, of the lines the one whose
    /// middle is nearest each point.
    fn opening_curves(
        &self,
        shape: &MockShape,
        opening: &mitcad_model_base::surface_modelling::OpeningEdges<'_>,
    ) -> Result<Vec<mitcad_model_base::surface_modelling::FreeEdgeCurve>, KernelError> {
        self.offered("opening_curves", "curves of free edges")?;
        self.call("opening_curves")?;
        let boundaries = self.open_boundaries(shape)?;
        let Some(boundary) = boundaries.get(opening.index) else {
            return Err(KernelError::failed(format!(
                "the body has no opening {} (it has {})",
                opening.index,
                boundaries.len()
            )));
        };
        let face = boundary.faces.first().cloned();
        if !opening.faces.is_empty() && !face.as_ref().is_some_and(|f| opening.faces.contains(f)) {
            return Ok(Vec::new());
        }
        let mut curves = self
            .free_edge_curves
            .borrow()
            .get(&opening.index)
            .cloned()
            .unwrap_or_default();
        if !opening.at.is_empty() {
            let middle = |curve: &mitcad_model_base::kernel::Curve3| match curve {
                mitcad_model_base::kernel::Curve3::Line { start, end } => {
                    Some(std::array::from_fn::<f64, 3, _>(|i| {
                        (start[i] + end[i]) / 2.0
                    }))
                }
                _ => None,
            };
            let mut nearest = Vec::new();
            for point in opening.at {
                let found = curves
                    .iter()
                    .filter_map(|c| middle(c).map(|m| (mitcad_vec3::distance(m, *point), c)))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, c)| c.clone());
                if let Some(curve) = found
                    && !nearest.contains(&curve)
                {
                    nearest.push(curve);
                }
            }
            curves = nearest;
        }
        Ok(curves
            .into_iter()
            .map(
                |curve| mitcad_model_base::surface_modelling::FreeEdgeCurve {
                    curve,
                    face: face.clone(),
                },
            )
            .collect())
    }

    /// A sheet of one face `<feature>:patch` over the body's bounds; the
    /// edges must be the body's and the opening one of its openings.
    fn patch_loop(
        &self,
        spec: &mitcad_model_base::surfaces::PatchLoopSpec<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        self.offered("patch_loop", "patches of edge loops")?;
        self.call("patch_loop")?;
        let boundary = match spec.boundary {
            mitcad_model_base::surfaces::PatchBoundary::Edges(edges) => {
                for edge in edges {
                    if spec.body.matching_edges(edge).is_empty() {
                        return Err(KernelError::failed(format!("the body has no edge {edge}")));
                    }
                }
                // Free edges beside the named ones (mitcad#1955): each
                // opening's index and how many points pick its edges.
                let mut parts: Vec<String> = edges.iter().map(ToString::to_string).collect();
                parts.extend(
                    spec.openings
                        .iter()
                        .map(|o| format!("opening {} at {}", o.index, o.at.len())),
                );
                // Sketch curves in the loop (mitcad#1972), by name.
                parts.extend(spec.curves.iter().map(|c| format!("curve {}", c.name)));
                format!("edges {}", parts.join(" "))
            }
            mitcad_model_base::surfaces::PatchBoundary::Opening(index) => {
                if index >= self.open_boundaries(spec.body)?.len() {
                    return Err(KernelError::failed(format!(
                        "the body has no opening {index}"
                    )));
                }
                format!("opening {index}")
            }
        };
        let own: Vec<String> = spec
            .edge_continuity
            .iter()
            .map(|(edge, g)| format!(" {edge}={}", g.as_str()))
            .collect();
        self.specs.borrow_mut().push(format!(
            "patch_loop({}: {boundary}, {}{}, {} points)",
            spec.feature,
            spec.continuity.as_str(),
            own.concat(),
            spec.points.len()
        ));
        Ok(MockShape {
            history: format!("patch_loop({},sheet)", spec.feature),
            faces: vec![FaceName::new(spec.feature, "patch", None)],
            edges: Vec::new(),
            bounds: spec.body.bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    /// A band named `band_top`, `band_bottom`, `band_side` and `band_edge`
    /// (no edge keys) within the body's bounds; the call is in `specs`
    /// (mitcad#459).
    fn rim_band(
        &self,
        spec: &mitcad_model_base::kernel::RimBandSpec<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        self.offered("rim_band", "lip and groove bands")?;
        self.call("rim_band")?;
        // Tangent following and a side's lean (mitcad#2511) only when
        // asked for, so that older specs read as before.
        let mut more = String::new();
        if spec.tangent {
            more.push_str(" tangent");
        }
        if spec.side_taper != 0.0 {
            more.push_str(&format!(" side_taper {}", number(spec.side_taper)));
        }
        self.specs.borrow_mut().push(format!(
            "rim_band {} on {} {} width {} free {} from {} to {}{more}",
            spec.feature,
            spec.face,
            if spec.outside { "outside" } else { "inside" },
            number(spec.width),
            number(spec.free),
            number(spec.start),
            number(spec.end)
        ));
        if !spec.body.has_face(spec.face) {
            return Err(KernelError::failed(format!(
                "the body has no face {}",
                spec.face
            )));
        }
        let face = |role: &str| FaceName::new(spec.feature, role, None);
        let [top, bottom, side, edge] =
            ["band_top", "band_bottom", "band_side", "band_edge"].map(face);
        Ok(MockShape {
            history: format!(
                "band({}:{}..{})",
                spec.feature,
                number(spec.start),
                number(spec.end)
            ),
            faces: vec![top.clone(), bottom.clone(), side.clone(), edge.clone()],
            edges: vec![
                (side.clone(), top.clone()),
                (side.clone(), bottom.clone()),
                (edge.clone(), top),
                (edge, bottom),
            ],
            bounds: spec.body.bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    /// The shapes' faces and edges together; a surface body unless
    /// `stitch_closes`. Only surface bodies have open edges, so several
    /// shapes of which fewer than two are surface bodies are not sewn to
    /// each other while a solid is among them: refused as the geometry
    /// kernel refuses them (mitcad#4246). Surface bodies alone are taken
    /// as sewn.
    fn stitch(&self, shapes: &[&MockShape], tolerance: f64) -> Result<MockShape, KernelError> {
        self.offered("stitch", "stitch")?;
        self.call("stitch")?;
        self.specs.borrow_mut().push(format!(
            "stitch({} bodies, {})",
            shapes.len(),
            number(tolerance)
        ));
        let sheets = shapes
            .iter()
            .filter(|shape| shape.history.contains(",sheet"))
            .count();
        if shapes.len() > 1 && sheets < 2 {
            return Err(KernelError::failed(KernelError::STITCH_NOTHING_SEWN));
        }
        let history = if self.stitch_closes.get() {
            format!("stitch({} bodies)", shapes.len())
        } else {
            format!("stitch({} bodies,sheet)", shapes.len())
        };
        Ok(MockShape::merged(history, shapes, &[]))
    }

    /// A solid with `front(<face>)`, `back(<face>)` and `wall(<face>)` for
    /// each face, over the sheet's bounds.
    fn thicken(
        &self,
        feature: FeatureUid,
        shape: &MockShape,
        thickness: f64,
        symmetric: bool,
    ) -> Result<MockShape, KernelError> {
        self.offered("thicken", "thicken")?;
        self.call("thicken")?;
        let side = if symmetric { "symmetric" } else { "one side" };
        self.specs.borrow_mut().push(format!(
            "thicken({feature}: {} faces, {}, {side})",
            shape.faces.len(),
            number(thickness)
        ));
        let mut faces = Vec::new();
        let mut edges = Vec::new();
        for face in &shape.faces {
            let of = |role: &str| {
                FaceName::new(feature, role, Some(RoleKey::Face(Box::new(face.clone()))))
            };
            let (front, back, wall) = (of("front"), of("back"), of("wall"));
            edges.push((front.clone(), wall.clone()));
            edges.push((back.clone(), wall.clone()));
            faces.extend([front, back, wall]);
        }
        Ok(MockShape {
            history: format!("thicken({feature},{},{side})", number(thickness)),
            faces,
            edges,
            bounds: shape.bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    /// The named faces of the sheet alone, with the edges between them.
    fn faces_sheet(&self, shape: &MockShape, faces: &[FaceName]) -> Result<MockShape, KernelError> {
        self.offered("faces_sheet", "selections of a surface's faces")?;
        self.call("faces_sheet")?;
        for face in faces {
            if !shape.has_face(face) {
                return Err(KernelError::failed(format!("the body has no face {face}")));
            }
        }
        let picked = |face: &FaceName| faces.iter().any(|f| face.matches(f));
        let kept: Vec<FaceName> = shape.faces.iter().filter(|f| picked(f)).cloned().collect();
        Ok(MockShape {
            history: format!("faces_sheet({} faces,sheet)", kept.len()),
            faces: kept,
            edges: shape
                .edges
                .iter()
                .filter(|(a, b)| picked(a) && picked(b))
                .cloned()
                .collect(),
            bounds: shape.bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    /// Drawings (mitcad#471): the twelve edges of each shape's box, all
    /// seen, each with its shape's index as its source (mitcad#1112); a
    /// section's (mitcad#717) what lies behind its plane of them, no farther
    /// than its depth (mitcad#6983, behind each leg of a longer line),
    /// and where the plane cuts the box as its cut face (the `drawn_cuts`
    /// instead when there are any, mitcad#1361); then the `drawn_curves`,
    /// seen (mitcad#1286); the `hidden_curves` when asked for hidden edges
    /// and the `tangent_curves` when asked for tangent ones (mitcad#3499);
    /// the `hidden_tangent_curves` when asked for both (mitcad#3571).
    /// A cross-section (mitcad#3892): only the cut faces and their sides,
    /// as lines, none of the boxes' edges or the curves; a shape the
    /// section leaves whole gives nothing; any other section none of such a
    /// shape that lies wholly where it takes the model away (mitcad#7007,
    /// as the kernel's mitcad#3228). A cross-section along an offset line
    /// (mitcad#4013): each leg's cut of the box within its stretch. Any other
    /// section along a line of more than one leg is cut leg by leg with
    /// `cuts_along_legs` (mitcad#6999), else by the section's plane alone.
    fn project_view(
        &self,
        shapes: &[&MockShape],
        spec: &mitcad_model_base::drawing_view::ViewSpec,
    ) -> Result<mitcad_model_base::drawing_view::ViewProjection, KernelError> {
        self.offered("project_view", "drawing views")?;
        use mitcad_model_base::drawing_view::{
            CutPath, ViewCurve, ViewEdge, ViewEdgeKind, ViewProjection,
        };
        self.call("project_view")?;
        self.projected
            .borrow_mut()
            .push(shapes.iter().map(|s| s.history.clone()).collect());
        self.projected_scales.borrow_mut().push(spec.scale);
        self.projected_sections.borrow_mut().push(spec.section);
        self.projected_paths
            .borrow_mut()
            .push(spec.section_path.clone());
        self.projected_uncut.borrow_mut().push(spec.uncut.clone());
        self.projected_locals.borrow_mut().push(spec.local.clone());
        // The front of the boxes, which local sections measure their depths
        // from (mitcad#3519).
        let front = shapes
            .iter()
            .filter_map(|s| s.bounds)
            .flat_map(|b| {
                (0..8).map(move |i| {
                    let p = [
                        if i & 1 == 0 { b.min[0] } else { b.max[0] },
                        if i & 2 == 0 { b.min[1] } else { b.max[1] },
                        if i & 4 == 0 { b.min[2] } else { b.max[2] },
                    ];
                    (0..3).map(|k| p[k] * spec.toward_eye[k]).sum::<f64>()
                })
            })
            .fold(f64::NEG_INFINITY, f64::max);
        let mut projection = ViewProjection {
            polygonal: self.projects_polygonal.get(),
            ..ViewProjection::default()
        };
        let section = spec.section.filter(|_| self.cuts_sections.get());
        // A cross-section (mitcad#3892): the cut faces and their sides
        // alone, nothing behind the plane.
        let cross = section.is_some_and(|c| c.cross_section);
        let side = |p: [f64; 3]| {
            section.map_or(-1.0, |c| {
                (0..3)
                    .map(|k| (p[k] - c.origin[k]) * c.normal[k])
                    .sum::<f64>()
            })
        };
        let lerp = |a: [f64; 3], b: [f64; 3], t: f64| -> [f64; 3] {
            std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
        };
        for (index, shape) in shapes.iter().enumerate() {
            let Some(b) = shape.bounds else { continue };
            // A shape the section leaves whole (mitcad#3135): all of its
            // box, no cut face.
            let whole = spec.uncut.contains(&index);
            let side = |p: [f64; 3]| if whole { -1.0 } else { side(p) };
            let corner = |i: usize| {
                [
                    if i & 1 == 0 { b.min[0] } else { b.max[0] },
                    if i & 2 == 0 { b.min[1] } else { b.max[1] },
                    if i & 4 == 0 { b.min[2] } else { b.max[2] },
                ]
            };
            // One of them wholly where the section takes the model away is
            // gone (a section by its plane alone for a longer line keeps
            // it).
            if whole
                && section.is_some()
                && !cross
                && (spec.section_path.is_none() || self.cuts_along_legs.get())
            {
                let left = spec.left_parts();
                let enters = (0..8).any(|i| {
                    [1, 2, 4].into_iter().any(|bit| {
                        i & bit == 0
                            && mitcad_model_base::section_legs::segment_enters(
                                &left,
                                corner(i),
                                corner(i | bit),
                            )
                    })
                });
                if !enters {
                    continue;
                }
            }
            // A cross-section along an offset line (mitcad#4013): each
            // leg's cut of the box within its stretch, its sides as lines;
            // nothing of a shape the section leaves whole.
            if let (true, Some(c), Some(CutPath::Offset { along, legs })) =
                (cross, section, &spec.section_path)
            {
                if whole {
                    continue;
                }
                for leg in legs {
                    let at = std::array::from_fn(|k| c.origin[k] + c.normal[k] * leg.depth);
                    let face: Vec<[f64; 2]> = box_cut_in_stretch(
                        b.min,
                        b.max,
                        at,
                        c.normal,
                        c.origin,
                        *along,
                        [leg.from, leg.to],
                        |p| spec.project(p),
                    )
                    .into_iter()
                    .map(|p| spec.project(p))
                    .collect();
                    if face.is_empty() {
                        continue;
                    }
                    let n = face.len();
                    for (k, a) in face.iter().enumerate() {
                        projection.edges.push(ViewEdge {
                            visible: true,
                            kind: ViewEdgeKind::Sharp,
                            curve: ViewCurve::Line(*a, face[(k + 1) % n]),
                            source: Some(index),
                        });
                    }
                    projection.cuts.push(vec![face]);
                    projection.cut_sources.push(Some(index));
                }
                continue;
            }
            // Any other section along a line of more than one leg
            // (mitcad#6999): what each leg shows of the box's edges and its
            // cut of the box, turned with the leg.
            if let (true, Some(c), Some(path)) =
                (self.cuts_along_legs.get(), section, &spec.section_path)
            {
                let along_legs = if whole {
                    vec![(
                        mitcad_model_base::transform::Transform::IDENTITY,
                        spec.whole_parts(),
                    )]
                } else {
                    (0..spec.turned_legs())
                        .map(|leg| (spec.leg_turn(leg), spec.leg_parts(leg, true)))
                        .collect()
                };
                for (turn, parts) in &along_legs {
                    for i in 0..8 {
                        for bit in [1, 2, 4] {
                            if i & bit != 0 {
                                continue;
                            }
                            let (p, q) = (corner(i), corner(i | bit));
                            let pieces =
                                mitcad_model_base::section_legs::segment_pieces(parts, p, q);
                            for (from, to) in pieces {
                                let drawn = |t: f64| spec.project(turn.apply_point(lerp(p, q, t)));
                                projection.edges.push(ViewEdge {
                                    visible: true,
                                    kind: ViewEdgeKind::Sharp,
                                    curve: ViewCurve::Line(drawn(from), drawn(to)),
                                    source: Some(index),
                                });
                            }
                        }
                    }
                }
                if whole {
                    continue;
                }
                // Each leg's plane, the stretch it cuts along it, and the
                // turn it is drawn with.
                let planes: Vec<_> = match path {
                    CutPath::Offset { along, legs } => legs
                        .iter()
                        .map(|leg| {
                            let at: [f64; 3] =
                                std::array::from_fn(|k| c.origin[k] + c.normal[k] * leg.depth);
                            (at, c.normal, c.origin, *along, [leg.from, leg.to], 0)
                        })
                        .collect(),
                    CutPath::Aligned(cut) => cut
                        .legs
                        .iter()
                        .enumerate()
                        .map(|(k, leg)| {
                            let stretch = [leg.from, leg.to];
                            (leg.start, leg.normal, leg.start, leg.along, stretch, k)
                        })
                        .collect(),
                };
                for (at, normal, start, along, stretch, leg) in planes {
                    let turn = spec.leg_turn(leg);
                    let seen = |p: [f64; 3]| spec.project(turn.apply_point(p));
                    let face: Vec<[f64; 2]> =
                        box_cut_in_stretch(b.min, b.max, at, normal, start, along, stretch, seen)
                            .into_iter()
                            .map(seen)
                            .collect();
                    if face.is_empty() {
                        continue;
                    }
                    for (k, a) in face.iter().enumerate() {
                        projection.edges.push(ViewEdge {
                            visible: true,
                            kind: ViewEdgeKind::Sharp,
                            curve: ViewCurve::Line(*a, face[(k + 1) % face.len()]),
                            source: Some(index),
                        });
                    }
                    projection.cuts.push(vec![face]);
                    projection.cut_sources.push(Some(index));
                }
                continue;
            }
            let mut crossings: Vec<[f64; 2]> = Vec::new();
            for i in 0..8 {
                for bit in [1, 2, 4] {
                    if i & bit != 0 {
                        continue;
                    }
                    let (mut p, mut q) = (corner(i), corner(i | bit));
                    let (sp, sq) = (side(p), side(q));
                    if sp > 1e-9 && sq > 1e-9 {
                        continue;
                    }
                    if (sp > 1e-9) != (sq > 1e-9) {
                        let cut = lerp(p, q, sp / (sp - sq));
                        crossings.push(spec.project(cut));
                        if sp > 1e-9 {
                            p = cut;
                        } else {
                            q = cut;
                        }
                    }
                    if cross {
                        continue;
                    }
                    // Nothing beyond the section's depth (mitcad#6983), of
                    // a shape it leaves whole neither.
                    for (from, to) in spec.within_depth(p, q) {
                        let a = if from == 0.0 { p } else { lerp(p, q, from) };
                        let b = if to == 1.0 { q } else { lerp(p, q, to) };
                        projection.edges.push(ViewEdge {
                            visible: true,
                            kind: ViewEdgeKind::Sharp,
                            curve: ViewCurve::Line(spec.project(a), spec.project(b)),
                            source: Some(index),
                        });
                    }
                }
            }
            if crossings.len() >= 3 && self.drawn_cuts.borrow().is_empty() {
                let n = crossings.len() as f64;
                let c = [
                    crossings.iter().map(|p| p[0]).sum::<f64>() / n,
                    crossings.iter().map(|p| p[1]).sum::<f64>() / n,
                ];
                crossings.sort_by(|a, b| {
                    (a[1] - c[1])
                        .atan2(a[0] - c[0])
                        .total_cmp(&(b[1] - c[1]).atan2(b[0] - c[0]))
                });
                if cross {
                    let n = crossings.len();
                    for (k, a) in crossings.iter().enumerate() {
                        projection.edges.push(ViewEdge {
                            visible: true,
                            kind: ViewEdgeKind::Sharp,
                            curve: ViewCurve::Line(*a, crossings[(k + 1) % n]),
                            source: Some(index),
                        });
                    }
                }
                projection.cuts.push(vec![crossings]);
                projection.cut_sources.push(Some(index));
            }
            // A local section (mitcad#3519) whose plane crosses the box:
            // its boundary within the box's outline in the view as its cut
            // face. The box's edges stay.
            if spec.section.is_none() && !whole {
                let along: Vec<f64> = (0..8)
                    .map(|i| {
                        (0..3)
                            .map(|k| corner(i)[k] * spec.toward_eye[k])
                            .sum::<f64>()
                    })
                    .collect();
                let (near, far) = along
                    .iter()
                    .fold((f64::NEG_INFINITY, f64::INFINITY), |(n, f), v| {
                        (n.max(*v), f.min(*v))
                    });
                let seen: Vec<[f64; 2]> = (0..8).map(|i| spec.project(corner(i))).collect();
                let low =
                    [0usize, 1].map(|k| seen.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min));
                let high = [0usize, 1]
                    .map(|k| seen.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max));
                for local in &spec.local {
                    let level = local.plane_at(front);
                    if !(level > far + 1e-9 && level < near - 1e-9) {
                        continue;
                    }
                    let face = clipped_to_box(&local.boundary, low, high);
                    if face.len() >= 3 {
                        projection.cuts.push(vec![face]);
                        projection.cut_sources.push(Some(index));
                    }
                }
            }
        }
        if section.is_some() {
            for face in self.drawn_cuts.borrow().iter() {
                projection.cuts.push(
                    face.iter()
                        .map(|lp| lp.iter().map(|p| spec.project(*p)).collect())
                        .collect(),
                );
                projection.cut_sources.push(None);
            }
        }
        for curve in self.drawn_curves.borrow().iter().filter(|_| !cross) {
            projection.edges.push(ViewEdge {
                visible: true,
                kind: ViewEdgeKind::Sharp,
                curve: ViewCurve::Polyline(curve.iter().map(|p| spec.project(*p)).collect()),
                source: None,
            });
        }
        for curve in self.body_curves.borrow().iter().filter(|_| !cross) {
            projection.edges.push(ViewEdge {
                visible: true,
                kind: ViewEdgeKind::Sharp,
                curve: ViewCurve::Polyline(curve.iter().map(|p| spec.project(*p)).collect()),
                source: Some(0),
            });
        }
        // A hollow box's cavity (mitcad#4116): its edges hidden from every
        // side, when asked for hidden edges.
        if let Some(wall) = self.hollow_walls.get().filter(|_| spec.hidden && !cross) {
            for (index, shape) in shapes.iter().enumerate() {
                let Some(b) = shape.bounds else { continue };
                let low: [f64; 3] = std::array::from_fn(|k| b.min[k] + wall);
                let high: [f64; 3] = std::array::from_fn(|k| b.max[k] - wall);
                if (0..3).any(|k| low[k] >= high[k]) {
                    continue;
                }
                let corner = |i: usize| -> [f64; 3] {
                    std::array::from_fn(|k| if i & (1 << k) == 0 { low[k] } else { high[k] })
                };
                for i in 0..8 {
                    for bit in [1, 2, 4] {
                        if i & bit != 0 {
                            continue;
                        }
                        projection.edges.push(ViewEdge {
                            visible: false,
                            kind: ViewEdgeKind::Sharp,
                            curve: ViewCurve::Line(
                                spec.project(corner(i)),
                                spec.project(corner(i | bit)),
                            ),
                            source: Some(index),
                        });
                    }
                }
            }
        }
        // Each box's own tangent line, when asked for (mitcad#5158).
        if self.box_tangent_lines.get() && spec.smooth && !cross {
            for (index, shape) in shapes.iter().enumerate() {
                let Some(b) = shape.bounds else { continue };
                let z = 0.5 * (b.min[2] + b.max[2]);
                projection.edges.push(ViewEdge {
                    visible: true,
                    kind: ViewEdgeKind::Smooth,
                    curve: ViewCurve::Line(
                        spec.project([b.min[0], b.min[1], z]),
                        spec.project([b.max[0], b.min[1], z]),
                    ),
                    source: Some(index),
                });
            }
        }
        // The hidden and the tangent lines, when asked for (mitcad#3499).
        let extra = [
            (spec.hidden, false, ViewEdgeKind::Sharp, &self.hidden_curves),
            (
                spec.smooth,
                true,
                ViewEdgeKind::Smooth,
                &self.tangent_curves,
            ),
            // Hidden tangent lines with both only (mitcad#3571).
            (
                spec.hidden && spec.smooth,
                false,
                ViewEdgeKind::Smooth,
                &self.hidden_tangent_curves,
            ),
        ];
        for (asked, visible, kind, curves) in extra {
            if !asked || cross {
                continue;
            }
            for curve in curves.borrow().iter() {
                projection.edges.push(ViewEdge {
                    visible,
                    kind,
                    curve: ViewCurve::Polyline(curve.iter().map(|p| spec.project(*p)).collect()),
                    source: None,
                });
            }
        }
        Ok(projection)
    }

    fn round_holes(
        &self,
        shape: &MockShape,
    ) -> Result<Vec<mitcad_model_base::drawing_view::RoundHole>, KernelError> {
        self.offered("round_holes", "round holes")?;
        self.call("round_holes")?;
        let (Some(diameter), Some(b)) = (self.box_holes.get(), shape.bounds) else {
            return Ok(Vec::new());
        };
        Ok(vec![mitcad_model_base::drawing_view::RoundHole {
            face: None,
            opening: [
                (b.min[0] + b.max[0]) / 2.0,
                (b.min[1] + b.max[1]) / 2.0,
                b.max[2],
            ],
            direction: [0.0, 0.0, -1.0],
            diameter,
            through: true,
            depth: b.max[2] - b.min[2],
            counterbore: None,
            countersink: None,
        }])
    }
    /// A face per curve and the caps, over the loops' bounds along the
    /// steps (mitcad#472).
    fn gear_sweep(
        &self,
        spec: &mitcad_model_base::kernel::GearSweepSpec<'_>,
    ) -> Result<MockShape, KernelError> {
        self.offered("gear_sweep", "gears")?;
        self.call("gear_sweep")?;
        let length: f64 = spec.steps.iter().map(|s| s.length).sum();
        let twist: f64 = spec.steps.iter().map(|s| s.twist).sum();
        self.specs.borrow_mut().push(format!(
            "gear_sweep {} at {:?} curves {} from {} length {} twist {}",
            spec.feature,
            spec.frame.origin,
            spec.loops.iter().map(Vec::len).sum::<usize>(),
            number(spec.start),
            number(length),
            number(twist)
        ));
        let mut points = Vec::new();
        for segment in spec.loops.iter().flatten() {
            for p in mitcad_model_base::segments::sample(&segment.geometry, 4) {
                for h in [spec.start, spec.start + length] {
                    let q = spec.frame.point(p);
                    let n = spec.frame.normal();
                    points.push(std::array::from_fn::<f64, 3, _>(|i| q[i] + n[i] * h));
                }
            }
        }
        mock_gear(
            spec.feature,
            spec.loops,
            &[spec.start_name, spec.end_name],
            points,
        )
    }

    fn gear_cone(
        &self,
        spec: &mitcad_model_base::kernel::GearConeSpec<'_>,
    ) -> Result<MockShape, KernelError> {
        self.offered("gear_cone", "bevel gears")?;
        self.call("gear_cone")?;
        self.specs.borrow_mut().push(format!(
            "gear_cone {} at {:?} apex {} scale {}",
            spec.feature,
            spec.frame.origin,
            number(spec.apex),
            number(spec.scale)
        ));
        let mut points = Vec::new();
        for segment in spec.loops.iter().flatten() {
            points.extend(
                mitcad_model_base::segments::sample(&segment.geometry, 4)
                    .into_iter()
                    .map(|p| spec.frame.point(p)),
            );
        }
        mock_gear(
            spec.feature,
            spec.loops,
            &["back", "front", "back_cone"],
            points,
        )
    }

    fn gear_loft(
        &self,
        spec: &mitcad_model_base::kernel::GearLoftSpec<'_>,
    ) -> Result<MockShape, KernelError> {
        self.offered("gear_loft", "crown gears")?;
        self.call("gear_loft")?;
        self.specs.borrow_mut().push(format!(
            "gear_loft {} sections {}",
            spec.feature,
            spec.sections.len()
        ));
        let mut points = Vec::new();
        for section in spec.sections {
            for segment in section.outline {
                points.extend(
                    mitcad_model_base::segments::sample(&segment.geometry, 4)
                        .into_iter()
                        .map(|p| section.frame.point(p)),
                );
            }
        }
        let loops: Vec<Vec<mitcad_model_base::segments::NamedSegment>> = spec
            .sections
            .first()
            .map(|s| vec![s.outline.to_vec()])
            .unwrap_or_default();
        mock_gear(
            spec.feature,
            &loops,
            &[spec.start_name, spec.end_name],
            points,
        )
    }

    // Surface modelling, surface sweeps (mitcad#455): sheets are shapes
    // whose history holds ",sheet"; each call is described in `specs`.

    /// The shape without the feature's faces in the roles, parts too.
    fn open_faces(
        &self,
        shape: &MockShape,
        feature: FeatureUid,
        roles: &[&str],
    ) -> Result<MockShape, KernelError> {
        self.offered("open_faces", "surface sweeps")?;
        self.call("open_faces")?;
        self.specs.borrow_mut().push(format!(
            "open_faces({feature}: {} of {} faces)",
            roles.join(","),
            shape.faces.len()
        ));
        Ok(open_mock(shape, feature, roles))
    }

    fn extrude_sheet(
        &self,
        spec: &ExtrudeFeatureSpec<'_, MockShape>,
        chains: &[Vec<PathCurve>],
    ) -> Result<MockShape, KernelError> {
        self.offered("extrude_sheet", "surface extrusions of curves")?;
        self.call("extrude_sheet")?;
        self.swept_chains
            .borrow_mut()
            .push((spec.feature, chains.to_vec()));
        let distance = |side: &ExtrudeSide<MockShape>| match side.end {
            SideEnd::Distance(d) => Ok(d),
            SideEnd::Target(_) | SideEnd::Mirrored => Err(KernelError::Unsupported(
                "a surface extrusion of curves to an object",
            )),
        };
        let one = distance(&spec.side1)?;
        let two = spec
            .side2
            .as_ref()
            .map(distance)
            .transpose()?
            .unwrap_or(0.0);
        self.specs.borrow_mut().push(format!(
            "extrude_sheet({}: {} along [{}] {} back {})",
            spec.feature,
            describe_chains(chains),
            spec.direction.map(|v| number(round(v))).join(", "),
            number(one),
            number(two)
        ));
        Ok(sheet_of_chains(
            format!("extrude_sheet({},sheet)", spec.feature),
            spec.feature,
            chains,
        ))
    }

    fn extrude_leaning_sheet(
        &self,
        spec: &ExtrudeFeatureSpec<'_, MockShape>,
        chains: &[Vec<PathCurve>],
        lean: &SheetLean,
    ) -> Result<MockShape, KernelError> {
        self.offered(
            "extrude_leaning_sheet",
            "a taper on a surface extrusion of curves",
        )?;
        self.call("extrude_leaning_sheet")?;
        let side = |side: &ExtrudeSide<MockShape>| match side.end {
            SideEnd::Distance(d) => Ok(format!(
                "{} at {} deg",
                number(d),
                number(round(side.taper.to_degrees()))
            )),
            // Mirrored goes beside a side up to an object alone.
            SideEnd::Target(_) | SideEnd::Mirrored => Err(KernelError::Unsupported(
                "a surface extrusion of curves to an object",
            )),
        };
        let one = side(&spec.side1)?;
        let two = match &spec.side2 {
            Some(two) => format!(" back {}", side(two)?),
            None => String::new(),
        };
        self.specs.borrow_mut().push(format!(
            "extrude_leaning_sheet({}: {} along [{}] {one}{two} to {} of [{}])",
            spec.feature,
            describe_chains(chains),
            spec.direction.map(|v| number(round(v))).join(", "),
            lean.left
                .iter()
                .map(|left| if *left { "left" } else { "right" })
                .collect::<Vec<_>>()
                .join(", "),
            lean.view.map(|v| number(round(v))).join(", ")
        ));
        Ok(sheet_of_chains(
            format!("extrude_leaning_sheet({},sheet)", spec.feature),
            spec.feature,
            chains,
        ))
    }

    fn revolve_sheet(
        &self,
        spec: &RevolveSpec<'_, MockShape>,
        chains: &[Vec<PathCurve>],
    ) -> Result<MockShape, KernelError> {
        self.offered("revolve_sheet", "surface revolutions of curves")?;
        self.call("revolve_sheet")?;
        self.specs.borrow_mut().push(format!(
            "revolve_sheet({}: {} angles {} {:?})",
            spec.feature,
            describe_chains(chains),
            number(spec.angle1),
            spec.angle2.map(number)
        ));
        Ok(sheet_of_chains(
            format!("revolve_sheet({},sheet)", spec.feature),
            spec.feature,
            chains,
        ))
    }

    fn sweep_sheet(
        &self,
        spec: &SweepSpec<'_>,
        chains: &[Vec<PathCurve>],
        surfaces: &[mitcad_model_base::sweeps::GuideSurface<'_, MockShape>],
    ) -> Result<MockShape, KernelError> {
        self.offered("sweep_sheet", "surface sweeps of curves")?;
        self.call("sweep_sheet")?;
        self.swept_paths
            .borrow_mut()
            .push((spec.feature, spec.path.to_vec()));
        self.swept_chains
            .borrow_mut()
            .push((spec.feature, chains.to_vec()));
        self.given_outlines.borrow_mut().push((
            spec.feature,
            chains.iter().map(|chain| ends_in_space(chain)).collect(),
        ));
        self.given_profiles.borrow_mut().push((
            spec.feature,
            chains
                .iter()
                .map(|chain| GivenProfile::chain(chain, None))
                .collect(),
        ));
        let path: Vec<&str> = spec.path.iter().map(|p| p.name.as_str()).collect();
        self.specs.borrow_mut().push(format!(
            "sweep_sheet({}: {} path {} extents {} {} {:?} end scale {})",
            spec.feature,
            describe_chains(chains),
            path.join(","),
            number(spec.extent1),
            number(spec.extent2),
            spec.orientation,
            number(spec.end_scale)
        ));
        // The options of mitcad#6975, when given.
        if let Some(last) = self.specs.borrow_mut().last_mut() {
            let names = |path: &[PathCurve]| {
                path.iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            };
            if spec.twist != 0.0 {
                last.push_str(&format!(" twist {}", number(spec.twist)));
            }
            if spec.taper != 0.0 {
                last.push_str(&format!(" taper {}", number(spec.taper)));
            }
            if let Some(guide) = spec.guide {
                last.push_str(&format!(" rail {} {:?}", names(guide.rail), guide.scaling));
                if let Some(rail2) = guide.rail2 {
                    last.push_str(&format!(" rail2 {}", names(rail2)));
                }
                if guide.point == mitcad_model_base::sweeps::RailPoint::Plane {
                    last.push_str(" rail point plane");
                }
            }
            if !surfaces.is_empty() {
                let faces: Vec<String> = surfaces.iter().map(|s| s.face.to_string()).collect();
                last.push_str(&format!(" surfaces {}", faces.join(",")));
            }
        }
        // A fixed binormal (mitcad#6994), when one is given.
        if let Some(b) = spec.binormal
            && let Some(last) = self.specs.borrow_mut().last_mut()
        {
            last.push_str(&format!(
                " binormal {} {} {}",
                number(b[0]),
                number(b[1]),
                number(b[2])
            ));
        }
        Ok(sheet_of_chains(
            format!("sweep_sheet({},sheet)", spec.feature),
            spec.feature,
            chains,
        ))
    }

    fn loft_sheet(
        &self,
        feature: FeatureUid,
        sections: &[Vec<PathCurve>],
        ruled: bool,
        closed: bool,
        merge_tangent_edges: bool,
    ) -> Result<MockShape, KernelError> {
        self.offered("loft_sheet", "surface lofts of curves")?;
        self.call("loft_sheet")?;
        if sections.len() < 2 {
            return Err(KernelError::failed("a loft needs two or more sections"));
        }
        self.swept_chains
            .borrow_mut()
            .push((feature, sections.to_vec()));
        self.given_profiles.borrow_mut().push((
            feature,
            sections
                .iter()
                .map(|chain| GivenProfile::chain(chain, None))
                .collect(),
        ));
        // Tangent Edges: Merge (mitcad#2162) only when set.
        let merged = if merge_tangent_edges {
            " tangent_edges merge"
        } else {
            ""
        };
        self.specs.borrow_mut().push(format!(
            "loft_sheet({feature}: {} ruled {ruled} closed {closed}{merged})",
            describe_chains(sections)
        ));
        Ok(sheet_of_chains(
            format!("loft_sheet({feature},sheet)"),
            feature,
            &sections[..1],
        ))
    }

    // Surface modelling: Offset Surface, Ruled Surface and Extend
    // (mitcad#455).

    /// A sheet of `<feature>:offset(<face>)` for each face (all when none
    /// is named; a named face must be the body's).
    fn offset_surface(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        faces: &[FaceName],
        distance: f64,
        chain: bool,
    ) -> Result<MockShape, KernelError> {
        self.offered("offset_surface", "offset surfaces")?;
        self.call("offset_surface")?;
        for face in faces {
            if !body.has_face(face) {
                return Err(KernelError::failed(format!("the body has no face {face}")));
            }
        }
        let offset: Vec<&FaceName> = if faces.is_empty() {
            body.faces.iter().collect()
        } else {
            body.faces
                .iter()
                .filter(|f| faces.iter().any(|r| f.matches(r)))
                .collect()
        };
        self.specs.borrow_mut().push(format!(
            "offset_surface({feature}: {} faces, {}, chain {chain})",
            offset.len(),
            number(distance)
        ));
        Ok(MockShape {
            history: format!("offset_surface({feature},sheet)"),
            faces: offset
                .into_iter()
                .map(|f| FaceName::new(feature, "offset", Some(RoleKey::Face(Box::new(f.clone())))))
                .collect(),
            edges: Vec::new(),
            bounds: body.bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    /// A sheet of `<feature>:ruled(<edge>)` for each edge (the body's).
    fn ruled_surface(
        &self,
        spec: &mitcad_model_base::surface_modelling::RuledSpec<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        self.offered("ruled_surface", "ruled surfaces")?;
        self.call("ruled_surface")?;
        for edge in spec.edges {
            if spec.body.matching_edges(edge).is_empty() {
                return Err(KernelError::failed(format!("the body has no edge {edge}")));
            }
        }
        self.specs.borrow_mut().push(format!(
            "ruled_surface({}: {} edges, {} openings, {}, {:?} angle {} direction {:?} flip {} {:?})",
            spec.feature,
            spec.edges.len(),
            spec.openings.len(),
            number(spec.distance),
            spec.mode,
            number(spec.angle),
            spec.direction,
            spec.flip,
            spec.corners
        ));
        Ok(MockShape {
            history: format!("ruled_surface({},sheet)", spec.feature),
            faces: spec
                .edges
                .iter()
                .map(|e| {
                    FaceName::new(
                        spec.feature,
                        "ruled",
                        Some(RoleKey::Edge(Box::new(e.clone()))),
                    )
                })
                // A free edge's strip after its face (an opening is a
                // face's here, `open_boundaries`).
                .chain(spec.openings.iter().filter_map(|o| {
                    spec.body.faces.get(o.index).map(|f| {
                        FaceName::new(
                            spec.feature,
                            "ruled",
                            Some(RoleKey::Face(Box::new(f.clone()))),
                        )
                    })
                }))
                .collect(),
            edges: Vec::new(),
            bounds: spec.body.bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    /// The body with its faces and edges, its history marked extended.
    fn extend_surface(
        &self,
        body: &MockShape,
        edges: &[EdgeName],
        openings: &[mitcad_model_base::surface_modelling::OpeningEdges<'_>],
        distance: f64,
        mode: mitcad_model_base::surface_modelling::ExtendMode,
    ) -> Result<MockShape, KernelError> {
        self.offered("extend_surface", "surface extensions")?;
        self.call("extend_surface")?;
        for edge in edges {
            if body.matching_edges(edge).is_empty() {
                return Err(KernelError::failed(format!("the body has no edge {edge}")));
            }
        }
        self.specs.borrow_mut().push(format!(
            "extend_surface({} edges, {} openings, {}, {})",
            edges.len(),
            openings.len(),
            number(distance),
            mode.as_str()
        ));
        let mut extended = body.clone();
        extended.history = format!("extend({},sheet)", body.history);
        Ok(extended)
    }

    // Surface modelling: Trim, Untrim, Unstitch and Reverse Normal
    // (mitcad#455).

    /// The body with its faces, its history marked trimmed; the tool and
    /// the keep points described.
    fn trim_surface(
        &self,
        spec: &mitcad_model_base::surface_modelling::TrimSpec<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        self.offered("trim_surface", "trimmed surfaces")?;
        self.call("trim_surface")?;
        let tool = match &spec.tool {
            mitcad_model_base::surface_modelling::TrimTool::Tool(ToolInput::Plane { .. }) => {
                "plane".to_owned()
            }
            mitcad_model_base::surface_modelling::TrimTool::Tool(ToolInput::Face {
                face, ..
            }) => {
                format!("face {face}")
            }
            mitcad_model_base::surface_modelling::TrimTool::Tool(ToolInput::Body { .. }) => {
                "body".to_owned()
            }
            mitcad_model_base::surface_modelling::TrimTool::Tool(ToolInput::Curves {
                curves,
                ..
            }) => {
                format!("regions of {} curves", curves.len())
            }
            mitcad_model_base::surface_modelling::TrimTool::Curves { chains, .. } => {
                format!("curves {}", describe_chains(chains))
            }
            // A curve feature's curve on the surface (mitcad#5358).
            mitcad_model_base::surface_modelling::TrimTool::OnSurface { chains } => {
                mock_curves_on(spec.body, chains)?;
                format!("curves on the surface {}", describe_chains(chains))
            }
        };
        let kept = if spec.keep_all {
            "all pieces".to_owned()
        } else {
            format!("{} keep points", spec.keep.len())
        };
        self.specs.borrow_mut().push(format!(
            "trim_surface({tool}, {kept}, extend {})",
            spec.extend
        ));
        let mut trimmed = spec.body.clone();
        trimmed.history = format!("trim({},sheet)", spec.body.history);
        Ok(trimmed)
    }

    /// The body with the face (in place), or a sheet of
    /// `<feature>:untrim(<face>)`.
    fn untrim_surface(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        face: &FaceName,
        holes: bool,
        outer: bool,
        in_place: bool,
    ) -> Result<MockShape, KernelError> {
        self.offered("untrim_surface", "untrimmed surfaces")?;
        self.call("untrim_surface")?;
        if !body.has_face(face) {
            return Err(KernelError::failed(format!("the body has no face {face}")));
        }
        self.specs.borrow_mut().push(format!(
            "untrim_surface({face}, holes {holes}, outer {outer}, in place {in_place})"
        ));
        if in_place {
            let mut untrimmed = body.clone();
            untrimmed.history = format!("untrim({},sheet)", body.history);
            return Ok(untrimmed);
        }
        Ok(MockShape {
            history: format!("untrim({feature},sheet)"),
            faces: vec![FaceName::new(
                feature,
                "untrim",
                Some(RoleKey::Face(Box::new(face.clone()))),
            )],
            edges: Vec::new(),
            bounds: body.bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    /// The faces left and a sheet of each named face (every face when none
    /// is named).
    fn unstitch(
        &self,
        body: &MockShape,
        faces: &[FaceName],
    ) -> Result<mitcad_model_base::kernel::Unstitched<MockShape>, KernelError> {
        self.offered("unstitch", "unstitch")?;
        self.call("unstitch")?;
        for face in faces {
            if !body.has_face(face) {
                return Err(KernelError::failed(format!("the body has no face {face}")));
            }
        }
        let apart = |face: &FaceName| MockShape {
            history: format!("unstitch({face},sheet)"),
            faces: vec![face.clone()],
            edges: Vec::new(),
            bounds: body.bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        };
        self.specs
            .borrow_mut()
            .push(format!("unstitch({} faces)", faces.len()));
        if faces.is_empty() {
            return Ok((None, body.faces.iter().map(apart).collect()));
        }
        let left: Vec<FaceName> = body
            .faces
            .iter()
            .filter(|f| !faces.iter().any(|r| f.matches(r)))
            .cloned()
            .collect();
        let rest = (!left.is_empty()).then(|| MockShape {
            history: format!("unstitch_rest({},sheet)", body.history),
            edges: body
                .edges
                .iter()
                .filter(|(a, b)| left.contains(a) && left.contains(b))
                .cloned()
                .collect(),
            faces: left,
            bounds: body.bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        });
        let pieces = body
            .faces
            .iter()
            .filter(|f| faces.iter().any(|r| f.matches(r)))
            .map(apart)
            .collect();
        Ok((rest, pieces))
    }

    /// The body with its history marked reversed.
    fn reverse_faces(
        &self,
        body: &MockShape,
        faces: &[FaceName],
    ) -> Result<MockShape, KernelError> {
        self.offered("reverse_faces", "reversed faces")?;
        self.call("reverse_faces")?;
        for face in faces {
            if !body.has_face(face) {
                return Err(KernelError::failed(format!("the body has no face {face}")));
            }
        }
        self.specs
            .borrow_mut()
            .push(format!("reverse_faces({} faces)", faces.len()));
        let mut turned = body.clone();
        turned.history = format!("reversed({})", body.history);
        Ok(turned)
    }

    // Surface modelling: Blend Surface, Boundary Surface, Match Surface and
    // Fair Surface (mitcad#455).

    /// A sheet of one face `<feature>:blend`; the ends described.
    fn blend_surface(
        &self,
        spec: &mitcad_model_base::surface_modelling::BlendSpec<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        self.offered("blend_surface", "blend surfaces")?;
        self.call("blend_surface")?;
        let mut ends = Vec::new();
        for end in [&spec.from, &spec.to] {
            ends.push(describe_body_edges(&end.edges)?);
            ends.push(format!(
                "{} bulge {}",
                end.continuity.as_str(),
                number(end.bulge)
            ));
        }
        if spec.reverse_pairing {
            ends.push("reverse pairing".to_string());
        }
        self.specs.borrow_mut().push(format!(
            "blend_surface({}: {})",
            spec.feature,
            ends.join(", ")
        ));
        Ok(one_face_sheet(spec.feature, "blend"))
    }

    /// A sheet of one face `<feature>:boundary`; the curves described.
    fn boundary_surface(
        &self,
        spec: &mitcad_model_base::surface_modelling::BoundarySpec<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        self.offered("boundary_surface", "boundary surfaces")?;
        use mitcad_model_base::surface_modelling::{BoundaryCurve, BoundaryCurves};
        self.call("boundary_surface")?;
        let describe = |curves: &[BoundaryCurve<'_, MockShape>]| -> Result<String, KernelError> {
            let mut parts = Vec::new();
            for curve in curves {
                parts.push(match curve {
                    BoundaryCurve::Curves {
                        chain,
                        continuity,
                        face,
                        normal_to,
                        ..
                    } => {
                        let mut text = format!(
                            "curves {} {}",
                            describe_chains(std::slice::from_ref(&chain.to_vec())),
                            continuity.as_str()
                        );
                        // The plane left at right angles (mitcad#6981).
                        if let Some(plane) = normal_to {
                            // (Adding 0 writes a normal's -0 as 0.)
                            let at = |v: [f64; 3]| v.map(|x| number(x + 0.0)).join(", ");
                            text.push_str(&format!(
                                " normal to ({}) at ({})",
                                at(plane.normal),
                                at(plane.origin)
                            ));
                        }
                        // The face a network's curve meets (mitcad#4571),
                        // which must be the body's.
                        match face {
                            Some(face) if !face.body.has_face(face.face) => {
                                return Err(KernelError::failed(format!(
                                    "the body has no face {}",
                                    face.face
                                )));
                            }
                            Some(face) => format!("{text} to {}", face.face),
                            None => text,
                        }
                    }
                    BoundaryCurve::Edges { edges, continuity } => {
                        format!("{} {}", describe_body_edges(edges)?, continuity.as_str())
                    }
                    BoundaryCurve::Point(p) => format!(
                        "point ({}, {}, {})",
                        number(p[0]),
                        number(p[1]),
                        number(p[2])
                    ),
                });
            }
            Ok(parts.join("; "))
        };
        let text = match spec.curves {
            BoundaryCurves::Loop {
                boundary,
                guides: [],
            } => format!("loop [{}]", describe(boundary)?),
            BoundaryCurves::Loop { boundary, guides } => format!(
                "loop [{}] guides [{}]",
                describe(boundary)?,
                describe(guides)?
            ),
            BoundaryCurves::Network { u, v } => {
                format!("u [{}] v [{}]", describe(u)?, describe(v)?)
            }
        };
        self.specs
            .borrow_mut()
            .push(format!("boundary_surface({}: {text})", spec.feature));
        Ok(one_face_sheet(spec.feature, "boundary"))
    }

    /// The body with its history marked matched; the face must be the
    /// body's (its only one when none is named).
    fn match_surface(
        &self,
        body: &MockShape,
        face: Option<&FaceName>,
        target: &mitcad_model_base::surface_modelling::BodyEdges<'_, MockShape>,
        continuity: mitcad_model_base::surfaces::PatchContinuity,
    ) -> Result<MockShape, KernelError> {
        self.offered("match_surface", "matched surfaces")?;
        self.call("match_surface")?;
        match face {
            Some(face) if !body.has_face(face) => {
                return Err(KernelError::failed(format!("the body has no face {face}")));
            }
            None if body.faces.len() != 1 => {
                return Err(KernelError::failed(format!(
                    "the body has {} faces; name the one to match",
                    body.faces.len()
                )));
            }
            _ => {}
        }
        self.specs.borrow_mut().push(format!(
            "match_surface({} to {}, {})",
            face.map_or_else(|| "its face".to_owned(), ToString::to_string),
            describe_body_edges(target)?,
            continuity.as_str()
        ));
        let mut matched = body.clone();
        matched.history = format!("matched({},sheet)", body.history);
        Ok(matched)
    }

    /// The body with its history marked faired.
    fn fair_surface(
        &self,
        body: &MockShape,
        faces: &[FaceName],
        fairing: mitcad_model_base::surface_modelling::Fairing,
    ) -> Result<MockShape, KernelError> {
        self.offered("fair_surface", "faired surfaces")?;
        self.call("fair_surface")?;
        for face in faces {
            if !body.has_face(face) {
                return Err(KernelError::failed(format!("the body has no face {face}")));
            }
        }
        self.specs.borrow_mut().push(format!(
            "fair_surface({} faces, strength {}, {} iterations, keep edges {}, {})",
            faces.len(),
            number(fairing.strength),
            fairing.iterations,
            fairing.keep_edges,
            number(fairing.tolerance)
        ));
        let mut faired = body.clone();
        faired.history = format!("faired({})", body.history);
        Ok(faired)
    }

    // Faces moved by a rigid motion (mitcad#343).

    /// The body with its history marked moved by the translation.
    fn move_faces(
        &self,
        _feature: FeatureUid,
        body: &MockShape,
        faces: &[FaceName],
        motion: &Transform,
    ) -> Result<MockShape, KernelError> {
        self.offered("move_faces", "move faces")?;
        self.call("move_faces")?;
        for face in faces {
            if !body.has_face(face) {
                return Err(KernelError::failed(format!("the body has no face {face}")));
            }
        }
        let [x, y, z] = motion.translation;
        Ok(MockShape {
            history: format!(
                "move_faces({},{} faces,{},{},{})",
                body.history,
                faces.len(),
                number(x),
                number(y),
                number(z)
            ),
            ..body.clone()
        })
    }

    // Extrusions of a planar body face (mitcad#535).

    /// A prism of the face, `face_prism(<feature>:<face>:<low>..<high>)`
    /// along the outward normal (`-` reversed), its sides named after the
    /// body's edges of the face and its caps after the key; a side up to a
    /// target (mitcad#2033) is 10 long, as an extrusion's in
    /// `extrude_feature`, and the spec names its target. A face with a
    /// surface other than a plane in `surfaces` is not planar; a mesh body's
    /// face has no surface. A profile offset (mitcad#3903) shows in the
    /// spec and moves the bounds in the face's plane.
    fn extrude_face(
        &self,
        spec: &mitcad_model_base::kernel::FaceExtrudeSpec<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        self.offered("extrude_face", "extrusions of body faces")?;
        self.call("extrude_face")?;
        let body = spec.body;
        let face = spec.face;
        let matching: Vec<&FaceName> = body.faces.iter().filter(|f| f.matches(face)).collect();
        if matching.is_empty() {
            return Err(KernelError::failed(format!("the body has no face {face}")));
        }
        if matching.len() > 1 {
            return Err(KernelError::failed(format!(
                "{face} names {} faces; an extrusion takes one face",
                matching.len()
            )));
        }
        if matches!(self.body_kind(body), Ok(BodyKind::Mesh)) {
            return Err(KernelError::failed(format!(
                "face {face} has no surface (a mesh body's triangles)"
            )));
        }
        // A curved face only along a direction, without a taper or a start
        // offset (mitcad#541).
        let tapered = spec.taper1 != 0.0 || (spec.side2.is_some() && spec.taper2 != 0.0);
        if let Some(surface) = self.surfaces.borrow().get(&face.to_string())
            && !matches!(surface, SurfaceGeometry::Plane { .. })
            && (spec.direction.is_none() || tapered || spec.start != 0.0)
        {
            return Err(KernelError::failed(format!(
                "face {face} is not planar: an extrusion takes a planar face"
            )));
        }
        // A profile offset (mitcad#3903) of a planar face only.
        if spec.profile_offset != 0.0
            && let Some(surface) = self.surfaces.borrow().get(&face.to_string())
            && !matches!(surface, SurfaceGeometry::Plane { .. })
        {
            return Err(KernelError::failed(format!(
                "face {face} is not planar: a profile offset takes a planar face"
            )));
        }
        // A side's length, 10 up to a target (mitcad#2033), and its text.
        let length = |side: &SideEnd<MockShape>| match side {
            SideEnd::Distance(d) => *d,
            SideEnd::Target(_) | SideEnd::Mirrored => 10.0,
        };
        let text = |side: &SideEnd<MockShape>| match side {
            SideEnd::Distance(d) => number(*d),
            SideEnd::Target(bound) => format!(
                "to {} offset {}",
                describe_target(&bound.target),
                number(bound.offset)
            ),
            SideEnd::Mirrored => "mirrored".to_owned(),
        };
        let (low, high) = match &spec.side2 {
            Some(two) => (-length(two), length(&spec.side1)),
            None => (0.0, length(&spec.side1)),
        };
        self.specs.borrow_mut().push(format!(
            "extrude_face {} {face} key {} {}from {}: {}{}{}{}{}{}{}",
            spec.feature,
            spec.key,
            if spec.reversed { "reversed " } else { "" },
            number(spec.start),
            text(&spec.side1),
            spec.side2
                .as_ref()
                .map(|side| format!("; {}", text(side)))
                .unwrap_or_default(),
            spec.direction
                .map(|d| format!(" along [{}]", d.map(|v| number(round(v))).join(", ")))
                .unwrap_or_default(),
            if tapered {
                format!(
                    " taper {} {}",
                    number(round(spec.taper1)),
                    number(round(spec.taper2))
                )
            } else {
                String::new()
            },
            // Taper Edges (mitcad#3910): each side's walls leaned one by one.
            [("walls1", &spec.walls1), ("walls2", &spec.walls2)]
                .iter()
                .filter_map(|(name, walls)| walls
                    .as_ref()
                    .map(|w| format!(" {name} [{}]", describe_walls(w))))
                .collect::<String>(),
            if spec.profile_offset != 0.0 {
                format!(" profile offset {}", number(spec.profile_offset))
            } else {
                String::new()
            },
            // The older way of an extrusion up to an object (mitcad#7495).
            if spec.direction_by_offset {
                " directed by its offset"
            } else {
                ""
            }
        ));
        let key = || Some(RoleKey::Face(Box::new(spec.key.clone())));
        let start = FaceName::new(spec.feature, "start", key());
        let end = FaceName::new(spec.feature, "end", key());
        let sides: Vec<FaceName> = body
            .edges
            .iter()
            .filter(|(a, b)| a.matches(face) || b.matches(face))
            .map(|(a, b)| {
                let edge = EdgeName::new(a.clone(), b.clone());
                FaceName::new(spec.feature, "side", Some(RoleKey::Edge(Box::new(edge))))
            })
            .collect();
        let mut edges = Vec::new();
        for (i, side) in sides.iter().enumerate() {
            edges.push((side.clone(), sides[(i + 1) % sides.len()].clone()));
            edges.push((side.clone(), start.clone()));
            edges.push((side.clone(), end.clone()));
        }
        let mut faces = vec![start, end];
        faces.extend(sides);
        // The body's bounds, across a face `face_plane` knows (an axis-aligned
        // plane) from the start to the far end along the sweep; in the
        // plane grown by a profile offset (mitcad#3903), shrunk inward.
        // A room's face is as large as the room (mitcad#7514).
        let across = match self.room_side(body, face) {
            Some((room, _)) => Some(room),
            None => body.bounds,
        };
        let bounds = match (across, self.face_plane(body, face)) {
            (Some(mut b), Ok(plane)) => {
                if let Some(k) = (0..3).find(|k| plane.normal[*k].abs() > 0.5) {
                    let along = if spec.reversed { -1.0 } else { 1.0 } * plane.normal[k];
                    let at = plane.origin[k] + plane.normal[k] * spec.start;
                    let (p, q) = (at + along * low, at + along * high);
                    b.min[k] = p.min(q);
                    b.max[k] = p.max(q);
                    for i in (0..3).filter(|i| *i != k) {
                        b.min[i] -= spec.profile_offset;
                        b.max[i] += spec.profile_offset;
                    }
                    if (0..3).any(|i| b.min[i] > b.max[i]) {
                        return Err(KernelError::failed(
                            "the inward profile offset is larger than the profile allows: \
                             nothing of it would be left",
                        ));
                    }
                }
                Some(b)
            }
            (bounds, _) => bounds,
        };
        Ok(MockShape {
            history: format!(
                "face_prism({}:{face}:{}{}..{})",
                spec.feature,
                if spec.reversed { "-" } else { "" },
                number(spec.start + low),
                number(spec.start + high)
            ),
            faces,
            edges,
            bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    // Revolutions of a planar body face (mitcad#539).

    /// A revolution of the face, `face_revolution(<feature>:<face>:<angle1>)`
    /// (`<angle1>+<angle2>` with two sides), its sides named after the
    /// body's edges of the face and, short of a full turn, its caps after
    /// the key; the body's bounds. A face with a surface other than a plane
    /// in `surfaces` is not planar; a mesh body's face has no surface.
    fn revolve_face(
        &self,
        spec: &mitcad_model_base::kernel::FaceRevolveSpec<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        self.offered("revolve_face", "revolutions of body faces")?;
        self.call("revolve_face")?;
        let body = spec.body;
        let face = spec.face;
        let matching: Vec<&FaceName> = body.faces.iter().filter(|f| f.matches(face)).collect();
        if matching.is_empty() {
            return Err(KernelError::failed(format!("the body has no face {face}")));
        }
        if matching.len() > 1 {
            return Err(KernelError::failed(format!(
                "{face} names {} faces; a revolution takes one face",
                matching.len()
            )));
        }
        if matches!(self.body_kind(body), Ok(BodyKind::Mesh)) {
            return Err(KernelError::failed(format!(
                "face {face} has no surface (a mesh body's triangles)"
            )));
        }
        if let Some(surface) = self.surfaces.borrow().get(&face.to_string())
            && !matches!(surface, SurfaceGeometry::Plane { .. })
        {
            return Err(KernelError::failed(format!(
                "face {face} is not planar: a revolution takes a planar face"
            )));
        }
        // Up to an object (mitcad#5751): the target's kind after the angles.
        let target = match &spec.target {
            None => String::new(),
            Some(mitcad_model_base::kernel::Target::Plane(plane)) => {
                format!(" to plane {:?} {:?}", plane.origin, plane.normal)
            }
            Some(mitcad_model_base::kernel::Target::Face {
                face: to, extend, ..
            }) => {
                format!(" to face {to} extend {extend}")
            }
            Some(mitcad_model_base::kernel::Target::Body { through, .. }) => {
                format!(" to body through {through}")
            }
        };
        self.specs.borrow_mut().push(format!(
            "revolve_face {} {face} key {} axis {:?} {:?} angles {} {:?}{target}",
            spec.feature,
            spec.key,
            spec.axis.origin,
            spec.axis.direction,
            number(spec.angle1),
            spec.angle2
        ));
        let full = spec.target.is_none()
            && spec.angle1 + spec.angle2.unwrap_or(0.0) >= std::f64::consts::TAU - 1e-9;
        let key = || Some(RoleKey::Face(Box::new(spec.key.clone())));
        let start = FaceName::new(spec.feature, "start", key());
        let end = FaceName::new(spec.feature, "end", key());
        let sides: Vec<FaceName> = body
            .edges
            .iter()
            .filter(|(a, b)| a.matches(face) || b.matches(face))
            .map(|(a, b)| {
                let edge = EdgeName::new(a.clone(), b.clone());
                FaceName::new(spec.feature, "side", Some(RoleKey::Edge(Box::new(edge))))
            })
            .collect();
        let mut edges = Vec::new();
        for (i, side) in sides.iter().enumerate() {
            edges.push((side.clone(), sides[(i + 1) % sides.len()].clone()));
            if !full {
                edges.push((side.clone(), start.clone()));
                edges.push((side.clone(), end.clone()));
            }
        }
        let mut faces = if full { Vec::new() } else { vec![start, end] };
        faces.extend(sides);
        Ok(MockShape {
            history: match &spec.target {
                // Up to an object (mitcad#5751).
                Some(_) => format!("face_revolution({}:{face}:to_object)", spec.feature),
                None => format!(
                    "face_revolution({}:{face}:{}{})",
                    spec.feature,
                    number(spec.angle1),
                    spec.angle2
                        .map(|a| format!("+{}", number(a)))
                        .unwrap_or_default()
                ),
            },
            faces,
            edges,
            bounds: body.bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    // Sweeps of a planar body face (mitcad#543).

    fn face_sweep(
        &self,
        spec: &SweepSpec<'_>,
        profile: &mitcad_model_base::sweeps::ProfileFace<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        self.offered("face_sweep", "sweeps of body faces")?;
        self.call("face_sweep")?;
        let (body, face) = (profile.body, profile.face);
        let matching = body.faces.iter().filter(|f| f.matches(face)).count();
        if matching != 1 {
            return Err(KernelError::failed(format!(
                "{face} names {matching} faces; a sweep takes one face"
            )));
        }
        let names: Vec<&str> = spec.path.iter().map(|p| p.name.as_str()).collect();
        self.specs.borrow_mut().push(format!(
            "face_sweep {} {face} key {} path {} {:?}",
            spec.feature,
            profile.key,
            names.join(","),
            spec.orientation
        ));
        let key = || Some(RoleKey::Face(Box::new(profile.key.clone())));
        let start = FaceName::new(spec.feature, "start", key());
        let end = FaceName::new(spec.feature, "end", key());
        let sides: Vec<FaceName> = body
            .edges
            .iter()
            .filter(|(a, b)| a.matches(face) || b.matches(face))
            .map(|(a, b)| {
                let edge = EdgeName::new(a.clone(), b.clone());
                FaceName::new(spec.feature, "side", Some(RoleKey::Edge(Box::new(edge))))
            })
            .collect();
        let mut edges = Vec::new();
        for (i, side) in sides.iter().enumerate() {
            edges.push((side.clone(), sides[(i + 1) % sides.len()].clone()));
            edges.push((side.clone(), start.clone()));
            edges.push((side.clone(), end.clone()));
        }
        let mut faces = vec![start, end];
        faces.extend(sides);
        Ok(MockShape {
            history: format!("face_sweep({}:{face})", spec.feature),
            faces,
            edges,
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    // The faces and edges queries' geometry (mitcad#714).

    /// With `lists_geometry`: each face's `face_geometry`, else its
    /// `face_plane` (a box's sides with `box_faces`); a face neither
    /// describes is a plane of unknown place (`Other`).
    fn face_geometries(
        &self,
        shape: &MockShape,
    ) -> Result<Vec<(Vec<String>, SurfaceGeometry)>, KernelError> {
        self.offered("face_geometries", "face geometries")?;
        self.face_read("face_geometries")?;
        if !self.lists_geometry.get() {
            return Err(KernelError::Unsupported("face geometries"));
        }
        let stored = self.stored_surfaces.borrow();
        Ok(shape
            .faces
            .iter()
            .map(|face| {
                let name = face.to_string();
                let surface = match stored.get(&name) {
                    Some(surface) => surface.clone(),
                    None => self.read_surface(shape, face),
                };
                (vec![name], surface)
            })
            .collect())
    }

    fn edge_geometries(
        &self,
        shape: &MockShape,
    ) -> Result<Vec<(Option<String>, CurveGeometry)>, KernelError> {
        self.offered("edge_geometries", "edge geometries")?;
        if !self.lists_geometry.get() {
            return Err(KernelError::Unsupported("edge geometries"));
        }
        let names = self.edges(shape)?;
        shape
            .edges
            .iter()
            .zip(names)
            // An edge the mock knows no curve of is left out, as a kernel
            // leaves out what it cannot describe (drawings' picks, mitcad#707).
            .filter_map(|((a, b), info)| {
                let edge = EdgeName::new(a.clone(), b.clone());
                let stored = info
                    .name
                    .as_ref()
                    .and_then(|n| self.stored_curves.borrow().get(n).cloned());
                let curve = match stored {
                    Some(curve) => curve,
                    None => self.edge_geometry(shape, &edge).ok()?,
                };
                Some(Ok((info.name, curve)))
            })
            .collect()
    }

    /// With `lists_geometry`: each face as `face_geometries` lists it, but
    /// one in `stored_surfaces` as `face_geometry` reads it (mitcad#3178).
    fn recognised_face_geometries(
        &self,
        shape: &MockShape,
        faces: &[usize],
    ) -> Result<Vec<SurfaceGeometry>, KernelError> {
        self.offered("recognised_face_geometries", "recognized face geometries")?;
        if !self.lists_geometry.get() {
            return Err(KernelError::Unsupported("recognized face geometries"));
        }
        faces
            .iter()
            .map(|&i| {
                let face = shape.faces.get(i).ok_or_else(|| {
                    KernelError::failed("a face asked for is past the body's faces")
                })?;
                Ok(self.read_surface(shape, face))
            })
            .collect()
    }

    /// With `lists_geometry`: each edge as `edge_geometry` reads it (one in
    /// `stored_curves` too, mitcad#3178), a degenerate one where it has
    /// none.
    fn recognised_edge_geometries(
        &self,
        shape: &MockShape,
        edges: &[usize],
    ) -> Result<Vec<CurveGeometry>, KernelError> {
        self.offered("recognised_edge_geometries", "recognized edge geometries")?;
        if !self.lists_geometry.get() {
            return Err(KernelError::Unsupported("recognized edge geometries"));
        }
        edges
            .iter()
            .map(|&i| {
                let (a, b) = shape.edges.get(i).ok_or_else(|| {
                    KernelError::failed("an edge asked for is past the body's edges")
                })?;
                let edge = EdgeName::new(a.clone(), b.clone());
                Ok(self
                    .edge_geometry(shape, &edge)
                    .unwrap_or_else(|_| CurveGeometry::Other {
                        kind: "degenerate".to_owned(),
                        start: [0.0; 3],
                        end: [0.0; 3],
                    }))
            })
            .collect()
    }

    fn face_bounding_boxes(
        &self,
        shape: &MockShape,
        faces: &[usize],
    ) -> Result<Vec<Option<BoundingBox>>, KernelError> {
        self.offered("face_bounding_boxes", "face bounding boxes")?;
        let boxes = self.item_boxes.borrow();
        faces
            .iter()
            .map(|&i| {
                let face = shape
                    .faces
                    .get(i)
                    .ok_or_else(|| KernelError::failed(format!("no face {i}")))?;
                if let Some(found) = boxes.get(&face.to_string()) {
                    return Ok(Some(*found));
                }
                Ok(shape.bounds.map(|bounds| {
                    let (mut min, mut max) = (bounds.min, bounds.max);
                    if let Some((axis, high)) = box_side(plain_role(face)) {
                        let at = if high { max[axis] } else { min[axis] };
                        min[axis] = at;
                        max[axis] = at;
                    }
                    BoundingBox { min, max }
                }))
            })
            .collect()
    }

    fn edge_bounding_boxes(
        &self,
        shape: &MockShape,
        edges: &[usize],
    ) -> Result<Vec<Option<BoundingBox>>, KernelError> {
        self.offered("edge_bounding_boxes", "edge bounding boxes")?;
        let infos = self.edges(shape)?;
        let boxes = self.item_boxes.borrow();
        edges
            .iter()
            .map(|&i| {
                let (a, b) = shape
                    .edges
                    .get(i)
                    .ok_or_else(|| KernelError::failed(format!("no edge {i}")))?;
                if let Some(found) = infos[i].name.as_ref().and_then(|name| boxes.get(name)) {
                    return Ok(Some(*found));
                }
                let (start, end) =
                    match self.edge_geometry(shape, &EdgeName::new(a.clone(), b.clone()))? {
                        CurveGeometry::Line { start, end }
                        | CurveGeometry::Circle { start, end, .. }
                        | CurveGeometry::Other { start, end, .. } => (start, end),
                    };
                Ok(Some(BoundingBox {
                    min: std::array::from_fn(|k| start[k].min(end[k])),
                    max: std::array::from_fn(|k| start[k].max(end[k])),
                }))
            })
            .collect()
    }

    /// The tool clipped to the box: its bounds are the box (mitcad#712).
    fn extended_tool(
        &self,
        tool: &ToolInput<'_, MockShape>,
        extend: bool,
        bounds: &BoundingBox,
    ) -> Result<MockShape, KernelError> {
        self.offered("extended_tool", "extended tools")?;
        self.call("extended_tool")?;
        let tool = match tool {
            ToolInput::Plane { .. } => "plane".to_owned(),
            ToolInput::Face { face, .. } => format!("face {face}"),
            ToolInput::Body { .. } => "body".to_owned(),
            ToolInput::Curves { .. } => "curves".to_owned(),
        };
        Ok(MockShape {
            history: format!("extended_tool({tool},{extend})"),
            faces: Vec::new(),
            edges: Vec::new(),
            bounds: Some(*bounds),
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    /// Where the plane crosses the edge's curve when `named_curves` gives
    /// it one (lines and points only): a line through the plane at one
    /// point, a line in it at its ends, a point on it.
    fn section_points(
        &self,
        shape: &MockShape,
        edge: &EdgeName,
        plane: &mitcad_model_base::datum::DatumPlane,
    ) -> Result<Vec<[f64; 3]>, KernelError> {
        self.offered("section_points", "section points")?;
        self.call("section_points")?;
        use mitcad_vec3::{dot, sub};
        let name = mitcad_model_base::topo::TopoName::Edge(edge.clone());
        let Some(curve) = self.named_curves.borrow().get(&name.to_string()).cloned() else {
            return Ok(Vec::new());
        };
        if shape.faces.is_empty() {
            return Ok(Vec::new());
        }
        let normal = plane.normal();
        let side = |p: [f64; 3]| dot(sub(p, plane.origin), normal);
        Ok(match curve {
            mitcad_model_base::kernel::Curve3::Point(p) if side(p).abs() < 1e-9 => vec![p],
            mitcad_model_base::kernel::Curve3::Line { start, end } => {
                let (a, b) = (side(start), side(end));
                if a.abs() < 1e-9 && b.abs() < 1e-9 {
                    vec![start, end]
                } else if (a > 1e-9 && b > 1e-9) || (a < -1e-9 && b < -1e-9) {
                    Vec::new()
                } else {
                    let t = a / (a - b);
                    vec![std::array::from_fn(|k| start[k] + t * (end[k] - start[k]))]
                }
            }
            _ => Vec::new(),
        })
    }

    /// Each picked edge (the named ones, then those at the faces named,
    /// each once) as its `edge_geometry` from start to end: two points (of
    /// an edge on no line and no circle those `curve_points` gives),
    /// three for a circle (start, centre, end; enough for tests). A name
    /// the shape lacks is an error (mitcad#957).
    fn edge_polylines(
        &self,
        shape: &MockShape,
        edges: &[EdgeName],
        faces: &[FaceName],
        _deflection: f64,
        _angle: f64,
    ) -> Result<Vec<Vec<[f64; 3]>>, KernelError> {
        self.offered("edge_polylines", "edge polylines")?;
        self.call("edge_polylines")?;
        let mut picked: Vec<EdgeName> = Vec::new();
        for edge in edges {
            let found = shape.matching_edges(edge);
            if found.is_empty() {
                return Err(KernelError::failed(format!("the body has no edge {edge}")));
            }
            for (a, b) in found {
                let name = EdgeName::new(a.clone(), b.clone());
                if !picked.contains(&name) {
                    picked.push(name);
                }
            }
        }
        for face in faces {
            if !shape.has_face(face) {
                return Err(KernelError::failed(format!("the body has no face {face}")));
            }
            for (a, b) in &shape.edges {
                if a.matches(face) || b.matches(face) {
                    let name = EdgeName::new(a.clone(), b.clone());
                    if !picked.contains(&name) {
                        picked.push(name);
                    }
                }
            }
        }
        picked
            .iter()
            .map(|edge| {
                if let Some(points) = self.sampled_edges.borrow().get(&edge.to_string()) {
                    return Ok(points.clone());
                }
                Ok(match self.edge_geometry(shape, edge)? {
                    CurveGeometry::Line { start, end } => vec![start, end],
                    CurveGeometry::Other { start, end, .. } => self
                        .curve_points
                        .borrow()
                        .get(&edge.to_string())
                        .cloned()
                        .unwrap_or_else(|| vec![start, end]),
                    CurveGeometry::Circle {
                        start, end, center, ..
                    } => vec![start, center, end],
                })
            })
            .collect()
    }

    /// A dogbone's reliefs (mitcad#1011): `dogbone`, `dogbone_start` and
    /// `dogbone_end` keyed by each picked edge (which must be the body's),
    /// by each picked face (the body's) or, for the whole body, without a
    /// key; within the body's bounds. The call is in `specs`; "dogbone" in
    /// `fail` fails it.
    fn dogbone_tool(
        &self,
        spec: &mitcad_model_base::kernel::DogboneSpec<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        self.offered("dogbone_tool", "dogbones")?;
        self.call("dogbone")?;
        let list = |names: Vec<String>| names.join(", ");
        self.specs.borrow_mut().push(format!(
            "dogbone {} diameter {} extra {} {:?} axis {:?} edges [{}] faces [{}]",
            spec.feature,
            number(spec.diameter),
            number(spec.extra),
            spec.kind,
            spec.axis,
            list(spec.edges.iter().map(ToString::to_string).collect()),
            list(spec.faces.iter().map(ToString::to_string).collect())
        ));
        let mut keys: Vec<Option<RoleKey>> = Vec::new();
        for edge in spec.edges {
            if spec.body.matching_edges(edge).is_empty() {
                return Err(KernelError::failed(format!("the body has no edge {edge}")));
            }
            keys.push(Some(RoleKey::Edge(Box::new(edge.clone()))));
        }
        for face in spec.faces {
            if !spec.body.has_face(face) {
                return Err(KernelError::failed(format!("the body has no face {face}")));
            }
            keys.push(Some(RoleKey::Face(Box::new(face.clone()))));
        }
        if keys.is_empty() {
            keys.push(None);
        }
        let mut faces = Vec::new();
        let mut edges = Vec::new();
        for key in keys {
            let [side, start, end] = ["dogbone", "dogbone_start", "dogbone_end"]
                .map(|role| FaceName::new(spec.feature, role, key.clone()));
            edges.push((side.clone(), start.clone()));
            edges.push((side.clone(), end.clone()));
            faces.extend([side, start, end]);
        }
        Ok(MockShape {
            history: format!("dogbone({}:{})", spec.feature, number(spec.diameter / 2.0)),
            faces,
            edges,
            bounds: spec.body.bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    // Emboss by projection (mitcad#1091).

    /// The profiles' prism one unit along the sketch normal, faces named
    /// as the projected tool's, with the history `project(<feature>:<face>
    /// by <depth>)`; the call in `specs` (`project F4 onto F2:side0 along
    /// 0 0 1 by 1`, with ` taper <t>` when the walls are tapered; further
    /// faces (mitcad#4633) joined by ` + `: `onto F2:a + F2:b`). The faces
    /// must be the body's; "projected_emboss" in `fail` fails it.
    fn projected_emboss(
        &self,
        spec: &mitcad_model_base::kernel::EmbossProjectSpec<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        self.offered("projected_emboss", "profiles projected onto faces")?;
        self.call("projected_emboss")?;
        for face in std::iter::once(spec.face).chain(spec.more_faces) {
            if !spec.body.has_face(face) {
                return Err(KernelError::failed(format!("the body has no face {face}")));
            }
        }
        let onto: Vec<String> = std::iter::once(spec.face)
            .chain(spec.more_faces)
            .map(ToString::to_string)
            .collect();
        self.specs.borrow_mut().push(format!(
            "project {} onto {} along {} by {}{}",
            spec.feature,
            onto.join(" + "),
            spec.direction.map(|v| number(round(v))).join(" "),
            number(spec.depth),
            taper_text(spec.taper)
        ));
        let mut shape = self.extrude(&ExtrudeSpec {
            feature: spec.feature,
            frame: spec.frame,
            regions: spec.regions,
            direction: spec.frame.normal(),
            start: 0.0,
            end: 1.0,
        })?;
        shape.history = format!(
            "project({}:{} by {})",
            spec.feature,
            spec.face,
            number(spec.depth)
        );
        for part in &mut shape.parts {
            part.history = shape.history.clone();
        }
        Ok(shape)
    }

    // Topology counts for Physical Properties (mitcad#1095).

    /// The faces and face-pair edges of the shape (of each solid of a
    /// shape of several), and the vertices by Euler's formula for closed
    /// shells without holes (V = E - F + 2 per solid): 6, 12 and 8 for a
    /// box.
    fn topology_counts(
        &self,
        shape: &MockShape,
    ) -> Result<mitcad_model_base::kernel::TopologyCounts, KernelError> {
        self.offered("topology_counts", "topology counts")?;
        let solids = shape.parts.len().max(1);
        let faces = shape.faces.len();
        let edges = shape.edges.len();
        Ok(mitcad_model_base::kernel::TopologyCounts {
            faces,
            edges,
            vertices: (edges + 2 * solids).saturating_sub(faces),
        })
    }

    // Outlines of faces seen along a direction (mitcad#1265).

    /// A face of `round_faces` seen along the direction
    /// ([`RoundFace::outline`]); other faces have no outline here.
    fn face_outline(
        &self,
        shape: &MockShape,
        face: &FaceName,
        direction: [f64; 3],
    ) -> Result<Vec<mitcad_model_base::kernel::Curve3>, KernelError> {
        self.offered("face_outline", "face outlines")?;
        self.call("face_outline")?;
        let Some(round) = self.round_faces.borrow().get(&face.to_string()).copied() else {
            return Err(KernelError::Unsupported("face outlines"));
        };
        Ok(if shape.has_face(face) {
            round.outline(direction)
        } else {
            Vec::new()
        })
    }

    /// The outline of the shape's bounds (a box) seen along the direction:
    /// the lines round its corners' convex hull in the plane at right
    /// angles to it through the origin.
    fn body_outline(
        &self,
        shape: &MockShape,
        direction: [f64; 3],
    ) -> Result<Vec<mitcad_model_base::kernel::Curve3>, KernelError> {
        use mitcad_vec3::{add_scaled, cross, dot, sub};
        self.offered("body_outline", "outlines of whole bodies")?;
        self.call("body_outline")?;
        let Some(bounds) = shape.bounds else {
            return Ok(Vec::new());
        };
        let mut corners: Vec<[f64; 3]> = bounds
            .corners()
            .map(|c| add_scaled(c, direction, -dot(c, direction)))
            .collect();
        corners.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let turn =
            |a: [f64; 3], b: [f64; 3], c: [f64; 3]| dot(cross(sub(b, a), sub(c, a)), direction);
        // Round the hull from an extreme corner, each time to the one that
        // leaves no other on its right.
        let mut hull = vec![corners[0]];
        loop {
            let at = hull[hull.len() - 1];
            let far = |p: [f64; 3]| dot(sub(p, at), sub(p, at));
            let next = corners
                .iter()
                .copied()
                .filter(|p| far(*p) > 1e-12)
                .reduce(|best, p| {
                    let side = turn(at, best, p);
                    if side < -1e-9 || (side <= 1e-9 && far(p) > far(best)) {
                        p
                    } else {
                        best
                    }
                });
            match next {
                Some(next) if hull.len() <= corners.len() => {
                    if sub(next, hull[0]).iter().all(|d| d.abs() < 1e-9) {
                        break;
                    }
                    hull.push(next);
                }
                _ => return Ok(Vec::new()),
            }
        }
        Ok((0..hull.len())
            .map(|k| mitcad_model_base::kernel::Curve3::Line {
                start: hull[k],
                end: hull[(k + 1) % hull.len()],
            })
            .collect())
    }

    /// The structure in `assemblies` for the path when asked for it, else
    /// the bodies of `read_file` (mitcad#1274).
    fn read_file_structure(
        &self,
        path: &str,
        options: &ReadOptions,
        keep_assembly: bool,
    ) -> Result<mitcad_model_base::exchange::FileRead<MockShape>, KernelError> {
        self.offered("read_file_structure", "the assembly structure of files")?;
        use mitcad_model_base::exchange::FileRead;
        if keep_assembly && let Some(assembly) = self.assemblies.borrow().get(path) {
            self.read_units.borrow_mut().push(options.unit_mm);
            self.read_transfer()?;
            return Ok(FileRead::Assembly(assembly.clone()));
        }
        self.read_file(path, options).map(FileRead::Bodies)
    }

    /// [`MockKernel::file_annotations`] of the path beside its structure.
    fn read_annotated_file(
        &self,
        path: &str,
        options: &ReadOptions,
        keep_assembly: bool,
    ) -> Result<mitcad_model_base::step_annotations::AnnotatedFile<MockShape>, KernelError> {
        let read = self.read_file_structure(path, options, keep_assembly)?;
        let known = self.file_annotations.borrow().get(path).cloned();
        let known = known.unwrap_or_default();
        Ok(mitcad_model_base::step_annotations::AnnotatedFile {
            read,
            annotations: known.annotations,
            pictures_only: known.pictures_only,
            left_out: known.left_out,
        })
    }

    // Empty results of booleans (mitcad#1273).

    /// No solid for an [`MockKernel::empty_results`] result; other shapes
    /// are not counted (as a kernel that cannot tell).
    fn solid_count(&self, shape: &MockShape) -> Result<usize, KernelError> {
        self.offered("solid_count", "solid counts")?;
        if shape.history.starts_with("empty(") || self.is_surface(shape) {
            Ok(0)
        } else if self.counts_solids.get() {
            Ok(fused_solids(shape))
        } else {
            Err(KernelError::Unsupported("solid counts"))
        }
    }

    /// Repeated parts (mitcad#1277): a shape whose history holds
    /// `part(<kind>;<x>,<y>,<z>)` is the part `<kind>` moved to (x, y, z),
    /// a copy of the first shape of its kind moved by the difference;
    /// other shapes copy none.
    fn rigid_copies(
        &self,
        bodies: &[&MockShape],
        _tolerance: f64,
    ) -> Result<Vec<mitcad_model_base::kernel::RigidCopy>, KernelError> {
        self.offered("rigid_copies", "repeated parts")?;
        self.call("rigid_copies")?;
        let by_size = self.copies_by_size.get();
        let parts: Vec<Option<(String, [f64; 3])>> = bodies
            .iter()
            .map(|b| {
                if by_size {
                    sized_part(b)
                } else {
                    mock_part(&b.history)
                }
            })
            .collect();
        Ok(parts
            .iter()
            .enumerate()
            .map(|(i, part)| {
                let first = part.as_ref().and_then(|(kind, at)| {
                    parts[..i]
                        .iter()
                        .position(|p| p.as_ref().is_some_and(|(k, _)| k == kind))
                        .map(|first| (first, *at))
                });
                match first {
                    Some((of, at)) => {
                        let from = parts[of].as_ref().expect("a part").1;
                        mitcad_model_base::kernel::RigidCopy {
                            of,
                            transform: Transform::translation(std::array::from_fn(|k| {
                                at[k] - from[k]
                            })),
                        }
                    }
                    None => mitcad_model_base::kernel::RigidCopy {
                        of: i,
                        transform: Transform::IDENTITY,
                    },
                }
            })
            .collect())
    }

    // Notice places (mitcad#1327).

    /// The places `note_places` holds for each note `notes` gives, in its
    /// order (none for a note without).
    fn note_places(&self, shape: &MockShape) -> Vec<Vec<mitcad_model_base::notice::NoticePlace>> {
        let places = self.note_places.borrow();
        self.notes
            .borrow()
            .iter()
            .filter(|(op, _)| shape.history.starts_with(&format!("{op}(")))
            .map(|(op, _)| places.get(op).cloned().unwrap_or_default())
            .collect()
    }

    // Intersection curves (mitcad#1405).

    /// Records the chains' curve names and directions in `specs`. The
    /// pieces of `crossing` when set; otherwise each curve of `first` (its
    /// lines and conics) at 32 points along its parameter, each point moved
    /// along `first_direction` onto the surface `second` makes swept along
    /// `second_direction` (its lines and circular arcs; the nearest such
    /// point), and lines between the points of neighbouring samples that
    /// reach it. Parallel directions are an error, as the OCCT kernel's.
    fn intersection_curves(
        &self,
        first: &[PathCurve],
        first_direction: [f64; 3],
        second: &[PathCurve],
        second_direction: [f64; 3],
    ) -> Result<Vec<mitcad_model_base::kernel::Curve3>, KernelError> {
        self.offered("intersection_curves", "intersection curves")?;
        use mitcad_model_base::kernel::Curve3;
        self.call("intersection_curves")?;
        let names = |path: &[PathCurve]| {
            path.iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(",")
        };
        let direction = |d: [f64; 3]| format!("{} {} {}", number(d[0]), number(d[1]), number(d[2]));
        self.specs.borrow_mut().push(format!(
            "intersection_curves {} along {} with {} along {}",
            names(first),
            direction(first_direction),
            names(second),
            direction(second_direction)
        ));
        if let Some(curves) = self.crossing.borrow().clone() {
            return Ok(curves);
        }
        let d1 = first_direction;
        let d2 = mitcad_vec3::unit(second_direction)
            .ok_or_else(|| KernelError::failed("no second direction"))?;
        if mitcad_vec3::norm(mitcad_vec3::cross(d1, d2)) <= 1e-9 * mitcad_vec3::norm(d1) {
            return Err(KernelError::failed(
                "the sketches' normals are parallel: the swept curves do not cross in a curve",
            ));
        }
        const SAMPLES: usize = 32;
        let mut points: Vec<Option<[f64; 3]>> = Vec::new();
        for (k, piece) in first.iter().enumerate() {
            for i in usize::from(k > 0)..=SAMPLES {
                let at = mock_curve_point(&piece.curve, i as f64 / SAMPLES as f64);
                points.push(at.and_then(|a| mock_crossing(a, d1, second, d2)));
            }
        }
        Ok(points
            .windows(2)
            .filter_map(|pair| match pair {
                [Some(a), Some(b)] if mitcad_vec3::distance(*a, *b) > 1e-12 => {
                    Some(Curve3::Line { start: *a, end: *b })
                }
                _ => None,
            })
            .collect())
    }

    // Narrow gaps between bodies that touch (mitcad#1672, `face_gaps`).
    fn face_separations(
        &self,
        _a: &MockShape,
        _b: &MockShape,
        within: f64,
    ) -> Result<Vec<mitcad_model_base::kernel::FaceSeparation>, KernelError> {
        self.offered("face_separations", "face separations")?;
        self.call("face_separations")?;
        match &*self.face_gaps.borrow() {
            Some(gaps) => Ok(gaps
                .iter()
                .filter(|gap| gap.distance < within)
                .copied()
                .collect()),
            None => Err(KernelError::Unsupported("face separations")),
        }
    }

    // Walls on the exact faces (mitcad#8036): a mock shape is its mesh, so
    // each face is a mesh's and no wall is measured again.
    fn wall_measure(
        &self,
        shape: &MockShape,
        _outside: bool,
    ) -> Result<Box<dyn mitcad_model_base::kernel::WallMeasure>, KernelError> {
        self.offered("wall_measure", "walls on the exact faces")?;
        Ok(Box::new(MeshWalls(shape.faces.len().max(1))))
    }

    // Flex (mitcad#1713).

    /// A straight route through the nodes in order: a line between each
    /// two neighbours that are apart and a sample at every node, its
    /// normal the face normal of the node (else the z axis, or the x axis,
    /// made square to the route) and its face that of the node when a
    /// neighbour lies on the same face. Records the nodes, the number of
    /// obstacles, the resting distance and the bend radii in `specs`, and
    /// gives `flex_problems` as the problems of the route. Nodes all at
    /// one point are an error.
    fn flex_route(&self, spec: &FlexRouteSpec<'_, MockShape>) -> Result<FlexRoute, KernelError> {
        self.offered("flex_route", "flex routes")?;
        use mitcad_model_base::kernel::Curve3;
        self.call("flex_route")?;
        let point = |p: [f64; 3]| format!("{},{},{}", number(p[0]), number(p[1]), number(p[2]));
        let nodes: Vec<String> = spec
            .nodes
            .iter()
            .map(|node| {
                let mut text = point(node.point);
                if let Some(face) = &node.face {
                    text.push_str(&format!(" on {}", face.face));
                }
                if let Some(direction) = node.direction {
                    text.push_str(&format!(" along {}", point(direction)));
                }
                if node.twist != 0.0 {
                    text.push_str(&format!(" twist {}", number(node.twist)));
                }
                text
            })
            .collect();
        self.specs.borrow_mut().push(format!(
            "flex_route {} nodes [{}] obstacles {} resting {} bend {:?} {:?}",
            spec.feature,
            nodes.join("; "),
            spec.obstacles.len(),
            number(spec.resting),
            spec.bend_radius,
            spec.bend_radius_edge
        ));
        let same_face = |a: &RouteNode<'_>, b: Option<&RouteNode<'_>>| match (a.face, b) {
            (Some(on), Some(other)) => other
                .face
                .is_some_and(|there| there.obstacle == on.obstacle && there.face == on.face),
            _ => false,
        };
        let mut curve = Vec::new();
        let mut samples: Vec<RouteSample> = Vec::new();
        let mut along = 0.0;
        for (i, node) in spec.nodes.iter().enumerate() {
            let before = i.checked_sub(1).and_then(|k| spec.nodes.get(k));
            let after = spec.nodes.get(i + 1);
            if let Some(before) = before {
                let step = mitcad_vec3::distance(before.point, node.point);
                if step > 1e-12 {
                    curve.push(Curve3::Line {
                        start: before.point,
                        end: node.point,
                    });
                }
                along += step;
            }
            let from = before.map_or(node.point, |n| n.point);
            let to = after.map_or(node.point, |n| n.point);
            let tangent = mitcad_vec3::unit(mitcad_vec3::sub(to, from)).unwrap_or([1.0, 0.0, 0.0]);
            let up = if tangent[2].abs() < 0.9 {
                [0.0, 0.0, 1.0]
            } else {
                [1.0, 0.0, 0.0]
            };
            let square = mitcad_vec3::cross(mitcad_vec3::cross(tangent, up), tangent);
            let normal = match node.face {
                Some(face) => face.normal,
                None => mitcad_vec3::unit(square).unwrap_or(up),
            };
            let on = match node.face {
                Some(face) if same_face(node, before) || same_face(node, after) => {
                    Some((face.obstacle, face.face.clone()))
                }
                _ => None,
            };
            samples.push(RouteSample {
                along,
                point: node.point,
                tangent,
                normal,
                node: Some(i),
                on,
            });
        }
        if curve.is_empty() {
            return Err(KernelError::failed("the nodes are all at one point"));
        }
        Ok(FlexRoute {
            curve,
            samples,
            problems: self.flex_problems.borrow().clone(),
        })
    }

    /// A shape with the faces `side<i>` (one of a round section, four of a
    /// rectangle, one for each segment of the outer loop of an outline),
    /// `inner<i>` likewise with a wall, `start` and `end`; records the kind
    /// of the section (a round one with its diameter), the wall and the
    /// number of samples in `specs`.
    fn flex_solid(&self, spec: &FlexSolidSpec<'_>) -> Result<MockShape, KernelError> {
        self.offered("flex_solid", "flex solids")?;
        self.call("flex_solid")?;
        let (kind, sides) = match spec.section {
            FlexSection::Round { diameter } => (format!("round {}", number(*diameter)), 1),
            FlexSection::Rectangular { .. } => ("rectangular".to_owned(), 4),
            FlexSection::Outline { loops } => {
                ("outline".to_owned(), loops.first().map_or(0, Vec::len))
            }
        };
        let names: Vec<&str> = spec.path.iter().map(|p| p.name.as_str()).collect();
        self.specs.borrow_mut().push(format!(
            "flex_solid {} path {} {kind} wall {:?} samples {}",
            spec.feature,
            names.join(","),
            spec.wall,
            spec.samples.len()
        ));
        let mut faces: Vec<FaceName> = (0..sides)
            .map(|i| FaceName::new(spec.feature, &format!("side{i}"), None))
            .collect();
        if spec.wall.is_some() {
            faces.extend(
                (0..sides).map(|i| FaceName::new(spec.feature, &format!("inner{i}"), None)),
            );
        }
        faces.extend(["start", "end"].map(|role| FaceName::new(spec.feature, role, None)));
        Ok(MockShape {
            history: format!("flex({}:{})", spec.feature, names.join(",")),
            faces,
            edges: Vec::new(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    /// The port set in `end_ports` for the cap face; a face the shape
    /// lacks is an error, one without a port set is unsupported.
    fn end_port(&self, shape: &MockShape, cap: &FaceName) -> Result<EndPort, KernelError> {
        self.offered("end_port", "end ports")?;
        self.call("end_port")?;
        if !shape.has_face(cap) {
            return Err(KernelError::failed(format!("the body has no face {cap}")));
        }
        self.end_ports
            .borrow()
            .get(&cap.to_string())
            .copied()
            .ok_or(KernelError::Unsupported("end ports"))
    }

    // Curve tools (mitcad#1777).

    /// Records the helix in `specs`; the curve as lines between its points
    /// at 32 a turn, each moved out by its share of the growth.
    fn helix_curve(
        &self,
        spec: &mitcad_model_base::kernel::HelixCurveSpec,
    ) -> Result<Vec<mitcad_model_base::kernel::Curve3>, KernelError> {
        self.offered("helix_curve", "growing helical curves")?;
        use mitcad_model_base::kernel::Curve3;
        self.call("helix_curve")?;
        self.specs.borrow_mut().push(format!(
            "helix_curve at {:?} along {:?} radius {} pitch {} revolutions {} left {} growth {}",
            spec.origin.map(|v| number(round(v))),
            spec.direction.map(|v| number(round(v))),
            number(round(spec.radius)),
            number(round(spec.pitch)),
            number(round(spec.revolutions)),
            spec.left_handed,
            number(round(spec.growth))
        ));
        let d = spec.direction;
        let y = mitcad_vec3::cross(d, spec.x_axis);
        let hand = if spec.left_handed { -1.0 } else { 1.0 };
        let steps = ((spec.revolutions * 32.0).ceil() as usize).max(1);
        let point = |i: usize| {
            let turns = spec.revolutions * i as f64 / steps as f64;
            let angle = hand * std::f64::consts::TAU * turns;
            let r = spec.radius + spec.growth * turns;
            std::array::from_fn(|k| {
                spec.origin[k]
                    + r * (angle.cos() * spec.x_axis[k] + angle.sin() * y[k])
                    + spec.pitch * turns * d[k]
            })
        };
        Ok((0..steps)
            .map(|i| Curve3::Line {
                start: point(i),
                end: point(i + 1),
            })
            .collect())
    }

    /// Records the two sides in `specs` (each part's history and faces);
    /// the pieces of `crossing` when set, else none.
    fn shape_section(
        &self,
        first: &[mitcad_model_base::kernel::SectionPart<'_, MockShape>],
        second: &[mitcad_model_base::kernel::SectionPart<'_, MockShape>],
    ) -> Result<Vec<mitcad_model_base::kernel::Curve3>, KernelError> {
        self.offered("shape_section", "sections of faces and bodies")?;
        self.call("shape_section")?;
        let side = |parts: &[mitcad_model_base::kernel::SectionPart<'_, MockShape>]| {
            parts
                .iter()
                .map(|part| {
                    if part.faces.is_empty() {
                        part.shape.history.clone()
                    } else {
                        let faces: Vec<String> =
                            part.faces.iter().map(ToString::to_string).collect();
                        format!("{}[{}]", part.shape.history, faces.join(","))
                    }
                })
                .collect::<Vec<_>>()
                .join(" + ")
        };
        self.specs.borrow_mut().push(format!(
            "shape_section {} with {}",
            side(first),
            side(second)
        ));
        Ok(self.crossing.borrow().clone().unwrap_or_default())
    }

    fn helix_sheet(
        &self,
        spec: &mitcad_model_base::sweeps::HelixSpec<'_, MockShape>,
        chains: &[Vec<PathCurve>],
    ) -> Result<MockShape, KernelError> {
        self.offered("helix_sheet", "helices of curves")?;
        self.call("helix_sheet")?;
        self.specs.borrow_mut().push(format!(
            "helix_sheet({}: {} axis {:?} {:?} pitch {} revolutions {} left {} growth {} ends {:?})",
            spec.feature,
            describe_chains(chains),
            spec.origin,
            spec.direction,
            number(spec.pitch),
            number(spec.revolutions),
            spec.left_handed,
            number(spec.growth),
            spec.ends
        ));
        Ok(sheet_of_chains(
            format!("helix_sheet({},sheet)", spec.feature),
            spec.feature,
            chains,
        ))
    }

    /// Records the solid in `specs`: a shape with the given faces, an edge
    /// for each two that share one, and the box of the vertices
    /// (mitcad#6787). Refused as the real kernel refuses it: faces that do
    /// not close and edges further off them than the tolerance.
    fn exact_body(
        &self,
        spec: &mitcad_model_base::exact_body::ExactBodySpec,
    ) -> Result<MockShape, KernelError> {
        self.call("exact_body")?;
        if !spec.closed() {
            return Err(KernelError::failed("exact body: its faces do not close"));
        }
        let off = spec.deviation();
        if off.is_nan() || off > spec.tolerance {
            return Err(KernelError::failed(format!(
                "exact body: an edge lies {off} mm off its face"
            )));
        }
        self.specs
            .borrow_mut()
            .push(format!("exact_body({} faces)", spec.faces.len()));
        let mut sharing: Vec<Vec<usize>> = vec![Vec::new(); spec.edges.len()];
        for (i, face) in spec.faces.iter().enumerate() {
            for used in face.loops.iter().flatten() {
                sharing[used.edge].push(i);
            }
        }
        let mut bounds: Option<BoundingBox> = None;
        for p in &spec.vertices {
            let point = BoundingBox { min: *p, max: *p };
            bounds = Some(match bounds {
                Some(b) => b.union(&point),
                None => point,
            });
        }
        // From the shape of nothing: whatever else a mock shape holds is empty.
        let mut shape =
            MockShape::merged(format!("exact_body({} faces)", spec.faces.len()), &[], &[]);
        shape.faces = spec.faces.iter().map(|f| f.name.clone()).collect();
        shape.edges = sharing
            .iter()
            .filter(|s| s.len() == 2 && s[0] != s[1])
            .map(|s| (spec.faces[s[0]].name.clone(), spec.faces[s[1]].name.clone()))
            .collect();
        shape.bounds = bounds;
        Ok(shape)
    }

    // Subdivision surfaces (mitcad#1757).

    /// Records the patches in `specs` (how many, whether they close); a
    /// shape with a face for each patch, an edge between two patches that
    /// share two corners, and the box of the poles.
    fn patch_body(
        &self,
        spec: &mitcad_model_base::kernel::PatchBodySpec<'_>,
    ) -> Result<MockShape, KernelError> {
        self.offered("patch_body", "bodies of surface patches")?;
        use mitcad_model_base::kernel::SurfacePatch;
        self.call("patch_body")?;
        self.specs.borrow_mut().push(format!(
            "patch_body({} patches, closed {})",
            spec.patches.len(),
            spec.closed
        ));
        let corners = |p: &SurfacePatch| -> [[f64; 3]; 4] {
            let (u, v) = (p.nu - 1, p.nv - 1);
            [
                p.poles[0],
                p.poles[u * p.nv],
                p.poles[u * p.nv + v],
                p.poles[v],
            ]
        };
        let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-9);
        let mut edges = Vec::new();
        for (i, a) in spec.patches.iter().enumerate() {
            let ca = corners(a);
            for b in &spec.patches[i + 1..] {
                let cb = corners(b);
                let shared = ca
                    .iter()
                    .filter(|p| cb.iter().any(|q| near(**p, *q)))
                    .count();
                if shared >= 2 {
                    edges.push((a.face.clone(), b.face.clone()));
                }
            }
        }
        let mut bounds: Option<BoundingBox> = None;
        for p in spec.patches.iter().flat_map(|patch| &patch.poles) {
            let point = BoundingBox { min: *p, max: *p };
            bounds = Some(match bounds {
                Some(b) => b.union(&point),
                None => point,
            });
        }
        let feature = spec
            .patches
            .first()
            .map_or_else(String::new, |p| p.face.feature.to_string());
        let sheet = if spec.closed { "" } else { ",sheet" };
        Ok(MockShape {
            history: format!("patches({feature}:{}{sheet})", spec.patches.len()),
            faces: spec.patches.iter().map(|p| p.face.clone()).collect(),
            edges,
            bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    // Fill Cavity (mitcad#1818).

    /// The empty spaces below the cap: first the space round the body (it
    /// touches the cap, a side and the bottom of the box), then each of
    /// `cavities` that reaches below the cap, with its walls (those the
    /// body has), the top when it reaches the cap and the box's bottom
    /// when it is open, its bounds clipped at the cap. The call is in
    /// `specs` (`cavity F5 top F5:fill at 0 0 20 normal 0 0 1 box -1 -1 -21
    /// .. 61 41 0`); "cavity_pieces" in `fail` fails it.
    fn cavity_pieces(
        &self,
        spec: &mitcad_model_base::kernel::CavitySpec<'_, MockShape>,
    ) -> Result<Vec<MockShape>, KernelError> {
        self.offered("cavity_pieces", "cavity fills")?;
        self.call("cavity_pieces")?;
        let text = |p: [f64; 3]| p.map(|x| number(round(x))).join(" ");
        self.specs.borrow_mut().push(format!(
            "cavity {} top {} at {} normal {} box {} .. {}",
            spec.feature,
            spec.top,
            text(spec.origin),
            text(spec.normal),
            text(spec.min),
            text(spec.max)
        ));
        let side = FaceName::new(spec.feature, "fill_side", Some(RoleKey::Index(0)));
        let bottom = FaceName::new(spec.feature, "fill_bottom", None);
        let mut pieces = vec![MockShape {
            history: format!("cavity({}:outside)", spec.body.history),
            faces: vec![spec.top.clone(), side.clone(), bottom.clone()],
            edges: vec![(spec.top.clone(), side)],
            bounds: spec.body.bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        }];
        let height = |p: [f64; 3]| {
            (0..3)
                .map(|k| (p[k] - spec.origin[k]) * spec.normal[k])
                .sum::<f64>()
        };
        for (k, cavity) in self.cavities.borrow().iter().enumerate() {
            let low = cavity
                .bounds
                .corners()
                .map(height)
                .fold(f64::INFINITY, f64::min);
            let high = cavity
                .bounds
                .corners()
                .map(height)
                .fold(f64::NEG_INFINITY, f64::max);
            if low >= -1e-9 {
                continue;
            }
            let mut faces: Vec<FaceName> = cavity
                .walls
                .iter()
                .filter(|wall| spec.body.has_face(wall))
                .cloned()
                .collect();
            if high >= -1e-9 {
                faces.push(spec.top.clone());
            }
            if cavity.open {
                faces.push(bottom.clone());
            }
            pieces.push(MockShape {
                history: format!("cavity({}:{})#{k}", spec.body.history, spec.top),
                faces,
                edges: Vec::new(),
                bounds: clipped(&cavity.bounds, spec.origin, spec.normal),
                parts: Vec::new(),
                prisms: Vec::new(),
            });
        }
        Ok(pieces)
    }

    // Sketches on cylindrical and conical faces (mitcad#1768).

    /// The cones of `end_cones` on the cylinder's side.
    fn end_cones(
        &self,
        _shape: &MockShape,
        cylinder: &Cylinder,
    ) -> Result<Vec<mitcad_model_base::analysis::EndCone>, KernelError> {
        self.offered("end_cones", "cones at a cylinder's ends")?;
        Ok(self
            .end_cones
            .borrow()
            .iter()
            .filter(|(internal, _)| *internal == cylinder.internal)
            .map(|(_, cone)| *cone)
            .collect())
    }

    /// The spans of `shape_cones`, else of `spans_along`, of the faces the
    /// shape has, together.
    fn faces_along(
        &self,
        shape: &MockShape,
        faces: &[FaceName],
        _axis: &Axis,
    ) -> Result<Option<[f64; 2]>, KernelError> {
        self.offered("faces_along", "faces along an axis")?;
        let spans = self.spans_along.borrow();
        let cones = self.shape_cones.borrow();
        if spans.is_empty() && cones.is_empty() {
            return Err(KernelError::Unsupported("faces along an axis"));
        }
        let span = |face: String| match cones.get(&(shape.history.clone(), face.clone())) {
            Some((_, span)) => Some(*span),
            None => spans.get(&face).copied(),
        };
        Ok(faces
            .iter()
            .filter(|face| shape.has_face(face))
            .filter_map(|face| span(face.to_string()))
            .reduce(|[a, b], [c, d]| [a.min(c), b.max(d)]))
    }

    /// With `rings_take_overlaps`: the overlap's box, all of it excused
    /// where there is a ring (mitcad#7255).
    fn without_rings(
        &self,
        overlap: &MockShape,
        rings: &[mitcad_model_base::analysis::Ring],
    ) -> Result<mitcad_model_base::analysis::WithoutRings<MockShape>, KernelError> {
        self.offered("without_rings", "overlaps without thread rings")?;
        if !self.rings_take_overlaps.get() {
            return Err(KernelError::Unsupported("overlaps without thread rings"));
        }
        let volume: f64 = overlap
            .bounds
            .map_or(0.0, |b| (0..3).map(|k| b.max[k] - b.min[k]).product());
        let (excused, remaining) = if rings.is_empty() {
            (0.0, volume)
        } else {
            (volume, 0.0)
        };
        Ok(mitcad_model_base::analysis::WithoutRings {
            excused,
            remaining,
            shape: overlap.clone(),
        })
    }

    /// The cone `shape_cones` or else `face_cones` holds for the face, if the
    /// shape has it.
    fn face_cone(
        &self,
        shape: &MockShape,
        face: &FaceName,
    ) -> Result<mitcad_model_base::kernel::ConeFace, KernelError> {
        self.offered("face_cone", "face cones")?;
        let on_shape = (shape.history.clone(), face.to_string());
        if let Some((cone, _)) = self.shape_cones.borrow().get(&on_shape)
            && shape.has_face(face)
        {
            return Ok(*cone);
        }
        match self.face_cones.borrow().get(&face.to_string()) {
            Some(cone) if shape.has_face(face) => Ok(*cone),
            _ => Err(KernelError::failed(format!("face {face} is not conical"))),
        }
    }

    /// A surface body of the bands `<feature>:band(<curve>)`, with the
    /// history `bands(<feature>:<curves>)`; the spec described in `specs`
    /// (`bands F5 c1 c2 about 0 0 0 along 0 0 1 radius 10 cone 0 from -1
    /// to 1`).
    fn wrapped_curves(
        &self,
        spec: &mitcad_model_base::kernel::WrappedCurvesSpec<'_>,
    ) -> Result<MockShape, KernelError> {
        self.offered("wrapped_curves", "curves laid onto curved faces")?;
        self.call("wrapped_curves")?;
        let axis = |v: [f64; 3]| v.map(number).join(" ");
        let names: Vec<&str> = spec.curves.iter().map(|c| c.name.as_str()).collect();
        self.specs.borrow_mut().push(format!(
            "bands {} {} about {} along {} radius {} cone {} from {} to {}",
            spec.feature,
            names.join(" "),
            axis(spec.axis.origin),
            axis(spec.axis.direction),
            number(spec.radius),
            number(spec.half_angle),
            number(spec.inner),
            number(spec.outer)
        ));
        let faces = spec
            .curves
            .iter()
            .map(|c| {
                let curve = mitcad_model_base::ids::EntityUid::parse_curve(&c.name)
                    .unwrap_or(mitcad_model_base::ids::EntityUid(0));
                FaceName::new(
                    spec.feature,
                    "band",
                    Some(RoleKey::Segment(SegmentKey::closed(curve))),
                )
            })
            .collect();
        Ok(MockShape {
            history: format!("bands({}:{})", spec.feature, names.join(",")),
            faces,
            edges: Vec::new(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    // Press Pull continued Straight or Along the walls (mitcad#1850).

    /// Records the call in `specs` (`press_pull <feature> <faces> <run>
    /// <distance>[ draft <angle>| scale <end>]`); the body with, for each
    /// face, a wall `side(E{…})` from each of its edges and the end
    /// `end(<face>)` beside the face, which keeps its name. A face with a
    /// surface other than a plane in `surfaces` is not flat; with
    /// `press_pull_along` in `fail`, Along is refused as walls that do not
    /// continue.
    fn press_pull(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        faces: &[FaceName],
        spec: &mitcad_model_base::kernel::PressPullSpec,
    ) -> Result<MockShape, KernelError> {
        self.offered("press_pull", "press pull straight or along the walls")?;
        use mitcad_model_base::kernel::{PressPullRun, PressPullTaper};
        self.call("press_pull")?;
        let mut picked: Vec<FaceName> = Vec::new();
        for reference in faces {
            let found: Vec<FaceName> = body
                .faces
                .iter()
                .filter(|f| f.matches(reference))
                .cloned()
                .collect();
            if found.is_empty() {
                return Err(KernelError::failed("the body has no such face"));
            }
            picked.extend(found);
        }
        for face in &picked {
            if let Some(surface) = self.surfaces.borrow().get(&face.to_string())
                && !matches!(surface, SurfaceGeometry::Plane { .. })
            {
                return Err(KernelError::failed(
                    "the face is not flat: Straight and Along the walls take a flat face; use Offset",
                ));
            }
        }
        if spec.run == PressPullRun::Along && self.fail.borrow().contains(&"press_pull_along") {
            return Err(KernelError::failed(
                "the walls do not continue as a turn or a straight run; use Offset or Straight",
            ));
        }
        let run = match spec.run {
            PressPullRun::Straight => "straight",
            PressPullRun::Along => "along",
        };
        let taper = match spec.taper {
            PressPullTaper::None => String::new(),
            PressPullTaper::Draft { angle } => format!(" draft {}", number(round(angle))),
            PressPullTaper::Scale { end } => format!(" scale {}", number(round(end))),
        };
        let names: Vec<String> = picked.iter().map(ToString::to_string).collect();
        self.specs.borrow_mut().push(format!(
            "press_pull {feature} {} {run} {}{taper}",
            names.join(","),
            number(spec.distance)
        ));
        let mut shape = body.clone();
        for face in &picked {
            let end = FaceName::new(feature, "end", Some(RoleKey::Face(Box::new(face.clone()))));
            let walls: Vec<FaceName> = body
                .edges
                .iter()
                .filter(|(a, b)| a.matches(face) || b.matches(face))
                .map(|(a, b)| {
                    let edge = EdgeName::new(a.clone(), b.clone());
                    FaceName::new(feature, "side", Some(RoleKey::Edge(Box::new(edge))))
                })
                .collect();
            for wall in &walls {
                shape.edges.push((wall.clone(), face.clone()));
                shape.edges.push((wall.clone(), end.clone()));
            }
            shape.faces.extend(walls);
            shape.faces.push(end);
        }
        shape.history = format!(
            "press_pull({},{run},{}{taper})",
            body.history,
            number(spec.distance)
        );
        Ok(shape)
    }

    /// The face's plane as `face_plane` gives it (an end cap's on the
    /// bounds; without bounds at the origin facing +z), its walls running
    /// straight along the normal, the reach half the bounds' diagonal
    /// across it; with `press_pull_along` in `fail`, the walls continue
    /// neither way.
    fn face_run(
        &self,
        body: &MockShape,
        face: &FaceName,
    ) -> Result<mitcad_model_base::kernel::FaceRun, KernelError> {
        self.offered("face_run", "how a face's walls continue")?;
        use mitcad_model_base::kernel::{FaceAlong, FaceRun};
        self.call("face_run")?;
        // A body without bounds (a revolution's): its face at the origin,
        // facing +z.
        let plane = match self.face_plane(body, face) {
            Err(_) if body.bounds.is_none() && body.has_face(face) => Plane {
                origin: [0.0; 3],
                normal: [0.0, 0.0, 1.0],
            },
            found => found?,
        };
        let reach = body.bounds.map_or(0.0, |b| {
            (0..3)
                .filter(|&k| plane.normal[k].abs() < 0.5)
                .map(|k| (b.max[k] - b.min[k]).powi(2))
                .sum::<f64>()
                .sqrt()
                / 2.0
        });
        let along = if self.fail.borrow().contains(&"press_pull_along") {
            FaceAlong::Refused {
                error:
                    "the walls do not continue as a turn or a straight run; use Offset or Straight"
                        .to_owned(),
            }
        } else {
            FaceAlong::Straight {
                direction: plane.normal,
            }
        };
        Ok(FaceRun {
            centre: plane.origin,
            normal: plane.normal,
            reach,
            along,
        })
    }

    // Remarks (mitcad#1914).

    /// The remarks `remarks` holds for the operations that made the shape.
    fn remarks(
        &self,
        shape: &MockShape,
    ) -> Vec<(String, Vec<mitcad_model_base::notice::NoticePlace>)> {
        self.remarks
            .borrow()
            .iter()
            .filter(|(op, _)| shape.history.starts_with(&format!("{op}(")))
            .map(|(_, remark)| remark.clone())
            .collect()
    }

    // STEP export of the component tree (mitcad#1915).

    fn write_step_tree(
        &self,
        path: &str,
        tree: &mitcad_model_base::exchange::ExportTree<'_, MockShape>,
        options: &ExportOptions,
    ) -> Result<Vec<mitcad_model_base::step_annotations::Unwritten>, KernelError> {
        self.offered("write_step_tree", "STEP component trees")?;
        if !self.step_trees.get() {
            return Err(KernelError::Unsupported("STEP component trees"));
        }
        self.call("write")?;
        self.write_units.borrow_mut().push(options.unit);
        self.written_face_colors.borrow_mut().push(
            tree.definitions
                .iter()
                .flat_map(|d| d.bodies.iter().map(|b| b.face_colors.to_vec()))
                .collect(),
        );
        self.written_tree_colors.borrow_mut().push(
            tree.definitions
                .iter()
                .flat_map(|d| d.bodies.iter().map(|b| (b.name.to_owned(), b.color)))
                .collect(),
        );
        let definitions = tree
            .definitions
            .iter()
            .map(|d| WrittenDefinition {
                name: d.name.clone(),
                bodies: d
                    .bodies
                    .iter()
                    .map(|b| (b.name.to_owned(), b.placements.to_vec()))
                    .collect(),
                instances: d.instances.clone(),
            })
            .collect();
        self.written_trees
            .borrow_mut()
            .push((path.to_owned(), definitions));
        self.written_body_products
            .borrow_mut()
            .push(tree.definitions.iter().map(|d| d.body_product).collect());
        self.written_annotations.borrow_mut().push((
            tree.definitions
                .iter()
                .map(|d| d.annotations.clone())
                .collect(),
            tree.views.clone(),
        ));
        Ok(self.unwritten.borrow().clone())
    }

    /// The face's `silhouettes` (mitcad#1909), whatever the direction, on
    /// a shape that has the face; unsupported for a face without them.
    fn face_silhouettes(
        &self,
        shape: &MockShape,
        face: &FaceName,
        _direction: [f64; 3],
    ) -> Result<Vec<mitcad_model_base::kernel::Curve3>, KernelError> {
        self.offered("face_silhouettes", "face silhouettes")?;
        self.call("face_silhouettes")?;
        let Some(curves) = self.silhouettes.borrow().get(&face.to_string()).cloned() else {
            return Err(KernelError::Unsupported("face silhouettes"));
        };
        Ok(if shape.has_face(face) {
            curves
        } else {
            Vec::new()
        })
    }

    // Flex drape (mitcad#1713).

    /// A stand-in of the chain: a grabbed point goes to its target, every
    /// other point that is not pinned moves 100 mm a second along gravity,
    /// and with gravity along -z stops on the top of an obstacle's bounds
    /// below it (the chain's resting distance above it), lying on the
    /// obstacle's `top` face (else its first). The chain rests once no
    /// point moved for 0.3 s. Records the points, the pinned ones, the
    /// grab and the number of obstacles in `specs`.
    fn flex_drape_step(
        &self,
        spec: &DrapeStepSpec<'_, MockShape>,
    ) -> Result<DrapeStep, KernelError> {
        self.offered("flex_drape_step", "hanging flex items")?;
        self.call("flex_drape_step")?;
        let pinned: Vec<String> = (0..spec.points.len())
            .filter(|i| spec.pinned.get(*i).copied().unwrap_or(false))
            .map(|i| i.to_string())
            .collect();
        self.specs.borrow_mut().push(format!(
            "flex_drape_step points {} pinned [{}] grab {:?} obstacles {} segment {} seconds {} damping {}",
            spec.points.len(),
            pinned.join(","),
            spec.grab.map(|(i, _)| i),
            spec.obstacles.len(),
            number(round(spec.segment)),
            number(round(spec.seconds)),
            number(round(spec.damping))
        ));
        if spec.points.len() < 2 || !(spec.segment > 0.0 && spec.segment.is_finite()) {
            return Err(KernelError::failed(
                "a hanging item needs two points or more",
            ));
        }
        let drop = 100.0 * spec.seconds;
        let mut moved = false;
        let mut points = spec.points.to_vec();
        let mut contacts: Vec<Option<DrapeContact>> = vec![None; points.len()];
        for (i, point) in points.iter_mut().enumerate() {
            if let Some((grabbed, target)) = spec.grab
                && grabbed == i
            {
                moved |= mitcad_vec3::distance(*point, target) > 1e-12;
                *point = target;
                continue;
            }
            if spec.pinned.get(i).copied().unwrap_or(false) {
                continue;
            }
            let mut to = mitcad_vec3::add(*point, mitcad_vec3::scale(spec.gravity, drop));
            if spec.gravity == [0.0, 0.0, -1.0] {
                for (k, shape) in spec.obstacles.iter().enumerate() {
                    let Some(bounds) = shape.bounds else {
                        continue;
                    };
                    let over = (bounds.min[0]..=bounds.max[0]).contains(&point[0])
                        && (bounds.min[1]..=bounds.max[1]).contains(&point[1]);
                    let floor = bounds.max[2] + spec.resting;
                    if over && point[2] >= floor - 1e-9 && to[2] <= floor {
                        to[2] = floor;
                        let face = shape
                            .faces
                            .iter()
                            .find(|f| f.role == "top")
                            .or(shape.faces.first())
                            .cloned();
                        contacts[i] = Some(DrapeContact {
                            obstacle: k,
                            face,
                            normal: [0.0, 0.0, 1.0],
                        });
                    }
                }
            }
            moved |= mitcad_vec3::distance(*point, to) > 1e-12;
            *point = to;
        }
        let still = if moved {
            0.0
        } else {
            spec.still + spec.seconds
        };
        let count = points.len();
        Ok(DrapeStep {
            points,
            velocities: vec![[0.0; 3]; count],
            normals: vec![[0.0, 0.0, 1.0]; count],
            contacts,
            still,
            at_rest: still >= 0.3,
            time: spec.seconds,
            carry: 0.0,
        })
    }

    /// The points to keep, the ends and every fourth point between them;
    /// records the points, the kept ones and the ports in `specs`.
    fn flex_drape_nodes(
        &self,
        spec: &DrapeNodesSpec<'_, MockShape>,
    ) -> Result<DrapeNodes, KernelError> {
        self.offered("flex_drape_nodes", "hanging flex items")?;
        self.call("flex_drape_nodes")?;
        let count = spec.points.len();
        if count < 2 {
            return Err(KernelError::failed(
                "a hanging item needs two points or more",
            ));
        }
        self.specs.borrow_mut().push(format!(
            "flex_drape_nodes points {count} keep {:?} ports {} {} tolerance {}",
            spec.keep,
            spec.start_port.is_some(),
            spec.end_port.is_some(),
            number(round(spec.tolerance))
        ));
        let mut nodes: Vec<usize> = (0..count).step_by(4).collect();
        nodes.extend(spec.keep.iter().copied().filter(|k| *k < count));
        nodes.push(count - 1);
        nodes.sort_unstable();
        nodes.dedup();
        Ok(DrapeNodes {
            nodes,
            deviation: Some(0.0),
        })
    }

    // Triangle meshes with their faces (mitcad#2385).

    /// [`Kernel::triangle_mesh`]'s box (counted as its call too), each
    /// side's two triangles on a face of [`MockShape::faces`]: side `i`
    /// (-Z, +Z, -Y, +Y, -X, +X) on face `i`, on face `i` modulo their
    /// number for a shape of fewer faces; with `box_faces` on the box's
    /// face that lies there (mitcad#6902). A mesh of `shape_meshes` has its
    /// triangles on the faces in turn, two on each.
    fn triangle_mesh_faces(
        &self,
        shape: &MockShape,
        tolerance: &mitcad_model_base::exchange::MeshTolerance,
    ) -> Result<mitcad_model_base::exchange::FacedTriangleMesh, KernelError> {
        self.offered("triangle_mesh_faces", "triangle meshes with their faces")?;
        self.call("triangle_mesh_faces")?;
        let mesh = self.triangle_mesh(shape, tolerance)?;
        let count = shape.faces.len().max(1);
        let own_mesh = self.shape_meshes.borrow().contains_key(&shape.history);
        let face_on = |side: usize| {
            (0..shape.faces.len())
                .find(|&face| !own_mesh && self.meshed_side(shape, face) == side)
                .unwrap_or(side % count)
        };
        let faces = (0..mesh.triangles.len())
            .map(|t| face_on(t / 2) as u32)
            .collect();
        Ok(mitcad_model_base::exchange::FacedTriangleMesh { mesh, faces })
    }

    // Minimum Radius (mitcad#2518).

    /// Each face's curvature by `surfaces`: one over a cylinder's, a
    /// sphere's or a cone's radius or a torus' minor radius; 0 for a plane,
    /// another surface or a face without one. Where: the middle of the box
    /// side [`Kernel::triangle_mesh_faces`] puts the face on (side `i` of
    /// -Z, +Z, -Y, +Y, -X, +X for face `i` modulo 6, or where `box_faces`
    /// has it; the origin without bounds). Every face, or each one named
    /// (an error for a name the shape lacks).
    fn face_curvatures(
        &self,
        shape: &MockShape,
        faces: &[FaceName],
    ) -> Result<Vec<mitcad_model_base::kernel::FaceCurvature>, KernelError> {
        self.offered("face_curvatures", "the curvature of faces")?;
        self.call("face_curvatures")?;
        let indices: Vec<usize> = if faces.is_empty() {
            (0..shape.faces.len()).collect()
        } else {
            let mut found = Vec::new();
            for face in faces {
                let i =
                    shape.faces.iter().position(|f| f == face).ok_or_else(|| {
                        KernelError::failed(format!("the body has no face {face}"))
                    })?;
                if !found.contains(&i) {
                    found.push(i);
                }
            }
            found
        };
        let surfaces = self.surfaces.borrow();
        Ok(indices
            .into_iter()
            .map(|i| {
                let curvature = match surfaces.get(&shape.faces[i].to_string()) {
                    Some(
                        SurfaceGeometry::Cylinder { radius, .. }
                        | SurfaceGeometry::Sphere { radius, .. }
                        | SurfaceGeometry::Cone { radius, .. },
                    ) => 1.0 / radius,
                    Some(SurfaceGeometry::Torus { minor_radius, .. }) => 1.0 / minor_radius,
                    _ => 0.0,
                };
                let at = shape.bounds.as_ref().map_or([0.0; 3], |b| {
                    let side = self.meshed_side(shape, i);
                    let axis = 2 - side / 2;
                    let mut middle: [f64; 3] = std::array::from_fn(|k| (b.min[k] + b.max[k]) / 2.0);
                    middle[axis] = if side % 2 == 1 {
                        b.max[axis]
                    } else {
                        b.min[axis]
                    };
                    middle
                });
                mitcad_model_base::kernel::FaceCurvature {
                    face: i,
                    curvature,
                    at,
                }
            })
            .collect())
    }

    // Isoparametric curves (mitcad#2522).

    /// Records the call in `specs` (`iso_curves <face> <u|v> at
    /// <fractions>` or `through <point>`). On a face whose surface is a
    /// cylinder in `surfaces` (u its angle from `default_x_axis` of its
    /// axis, v the height along the axis over the shape's box): a u curve
    /// is the line along the axis across the box, a v curve the whole
    /// circle; on other faces, across the shape's box, a u curve the line
    /// along Y at its share of the box's X, a v curve the line along X at
    /// its share of Y. A point gives the share where it lies.
    fn iso_curves(
        &self,
        shape: &MockShape,
        face: &FaceName,
        held: mitcad_model_base::kernel::IsoParameter,
        place: &mitcad_model_base::kernel::IsoPlace,
    ) -> Result<Vec<mitcad_model_base::kernel::IsoCurve>, KernelError> {
        self.offered("iso_curves", "isoparametric curves")?;
        use mitcad_model_base::kernel::{Curve3, IsoCurve, IsoParameter, IsoPlace};
        use mitcad_vec3::{add, cross, dot, scale, sub, unit};
        self.call("iso_curves")?;
        if !shape.has_face(face) {
            return Err(KernelError::failed(format!("the body has no face {face}")));
        }
        let hold_u = held == IsoParameter::U;
        let direction = if hold_u { "u" } else { "v" };
        let bounds = shape.bounds.ok_or(KernelError::Unsupported(
            "isoparametric curves of a shape without a box",
        ))?;
        let cylinder = match self.surfaces.borrow().get(&face.to_string()) {
            Some(SurfaceGeometry::Cylinder {
                origin,
                axis,
                radius,
            }) => Some((*origin, unit(*axis).unwrap_or([0.0, 0.0, 1.0]), *radius)),
            _ => None,
        };
        // Along the cylinder's axis, the box's reach either way.
        let reach = |origin: [f64; 3], axis: [f64; 3]| {
            let along: Vec<f64> = bounds
                .corners()
                .map(|c| dot(sub(c, origin), axis))
                .collect();
            (
                along.iter().copied().fold(f64::INFINITY, f64::min),
                along.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            )
        };
        let fractions: Vec<f64> = match place {
            IsoPlace::Fractions(fractions) => {
                self.specs.borrow_mut().push(format!(
                    "iso_curves {face} {direction} at {}",
                    fractions
                        .iter()
                        .map(|f| number(round(*f)))
                        .collect::<Vec<_>>()
                        .join(",")
                ));
                if fractions.iter().any(|f| !(0.0..=1.0).contains(f)) {
                    return Err(KernelError::failed(
                        "an isoparametric curve's position must lie from 0 to 1 across the face",
                    ));
                }
                fractions.clone()
            }
            IsoPlace::Through(point) => {
                self.specs.borrow_mut().push(format!(
                    "iso_curves {face} {direction} through {:?}",
                    point.map(|v| number(round(v)))
                ));
                let share = match cylinder {
                    Some((origin, axis, _)) if hold_u => {
                        let x = mitcad_model_base::datum::default_x_axis(axis);
                        let y = cross(axis, x);
                        let off = sub(*point, origin);
                        dot(off, y)
                            .atan2(dot(off, x))
                            .rem_euclid(std::f64::consts::TAU)
                            / std::f64::consts::TAU
                    }
                    Some((origin, axis, _)) => {
                        let (low, high) = reach(origin, axis);
                        (dot(sub(*point, origin), axis) - low) / (high - low)
                    }
                    None => {
                        let k = if hold_u { 0 } else { 1 };
                        (point[k] - bounds.min[k]) / (bounds.max[k] - bounds.min[k])
                    }
                };
                vec![share.clamp(0.0, 1.0)]
            }
        };
        Ok(fractions
            .iter()
            .map(|&f| {
                let piece = match cylinder {
                    Some((origin, axis, radius)) => {
                        let x = mitcad_model_base::datum::default_x_axis(axis);
                        let y = cross(axis, x);
                        let (low, high) = reach(origin, axis);
                        if hold_u {
                            let angle = std::f64::consts::TAU * f;
                            let out = add(
                                scale(x, radius * angle.cos()),
                                scale(y, radius * angle.sin()),
                            );
                            Curve3::Line {
                                start: add(add(origin, out), scale(axis, low)),
                                end: add(add(origin, out), scale(axis, high)),
                            }
                        } else {
                            Curve3::Conic {
                                center: add(origin, scale(axis, low + (high - low) * f)),
                                normal: axis,
                                x_axis: x,
                                major: radius,
                                minor: radius,
                                start: 0.0,
                                end: std::f64::consts::TAU,
                                closed: true,
                            }
                        }
                    }
                    None => {
                        let (k, other) = if hold_u { (0, 1) } else { (1, 0) };
                        let mut start = bounds.min;
                        start[k] = bounds.min[k] + (bounds.max[k] - bounds.min[k]) * f;
                        start[2] = bounds.max[2];
                        let mut end = start;
                        end[other] = bounds.max[other];
                        Curve3::Line { start, end }
                    }
                };
                IsoCurve {
                    pieces: vec![piece],
                }
            })
            .collect())
    }
    // Surface quality analyses (mitcad#2517).

    /// The sides of [`Kernel::face_meshes`]' box (the tolerance goes to
    /// `mesh_tolerances` too) of the faces named, every face's for none
    /// (face `i` on side `i` modulo 6), flat: each vertex with its side's
    /// normal and no curvature. A name the shape lacks is an error.
    fn surface_samples(
        &self,
        shape: &MockShape,
        faces: &[FaceName],
        tolerance: &mitcad_model_base::exchange::MeshTolerance,
    ) -> Result<mitcad_model_base::surface_quality::SurfaceSamples, KernelError> {
        self.offered("surface_samples", "the curvature of faces")?;
        self.call("surface_samples")?;
        self.mesh_tolerances.borrow_mut().push(*tolerance);
        let mut samples = mitcad_model_base::surface_quality::SurfaceSamples::default();
        for (quad, normal) in mock_face_sides(shape, faces)? {
            let first = samples.vertices.len() as u32;
            samples.vertices.extend(quad);
            samples.normals.extend([normal; 4]);
            samples.curvatures.extend([[0.0, 0.0]; 4]);
            samples
                .triangles
                .extend([[first, first + 1, first + 2], [first, first + 2, first + 3]]);
            samples.face_triangles.push(2);
        }
        Ok(samples)
    }

    /// Each face's side (as [`Kernel::surface_samples`] finds it) crossed
    /// by `count` straight lines each way, of two points, square to its
    /// edges at (i + 1) / (count + 1) of the way, without curvature.
    fn face_isocurves(
        &self,
        shape: &MockShape,
        faces: &[FaceName],
        count: u32,
        _deviation: f64,
    ) -> Result<Vec<mitcad_model_base::surface_quality::IsoCurve>, KernelError> {
        self.offered("face_isocurves", "iso curves of faces")?;
        self.call("face_isocurves")?;
        let mut curves = Vec::new();
        for (face, (quad, normal)) in mock_face_sides(shape, faces)?.into_iter().enumerate() {
            let along = |from: [f64; 3], to: [f64; 3], t: f64| -> [f64; 3] {
                std::array::from_fn(|k| from[k] + t * (to[k] - from[k]))
            };
            for along_u in [true, false] {
                for i in 0..count {
                    let at = f64::from(i + 1) / f64::from(count + 1);
                    let (start, end) = if along_u {
                        (along(quad[0], quad[3], at), along(quad[1], quad[2], at))
                    } else {
                        (along(quad[0], quad[1], at), along(quad[3], quad[2], at))
                    };
                    curves.push(mitcad_model_base::surface_quality::IsoCurve {
                        face: face as u32,
                        along_u,
                        at,
                        points: vec![start, end],
                        normals: vec![normal; 2],
                        curvatures: vec![0.0; 2],
                    });
                }
            }
        }
        Ok(curves)
    }

    // Vertices by place for Replace Component (mitcad#2677).

    /// The vertices set in `vertex_points` whose faces the shape all has,
    /// in the order of their names.
    fn vertex_positions(
        &self,
        shape: &MockShape,
    ) -> Result<Vec<(Option<String>, mitcad_model_base::datum::Vec3)>, KernelError> {
        self.offered("vertex_positions", "vertex positions")?;
        let faces: BTreeSet<String> = shape.faces.iter().map(ToString::to_string).collect();
        Ok(self
            .vertex_points
            .borrow()
            .iter()
            .filter(|(name, _)| {
                name.parse::<mitcad_model_base::topo::VertexName>()
                    .is_ok_and(|v| v.faces().iter().all(|f| faces.contains(&f.to_string())))
            })
            .map(|(name, point)| (Some(name.clone()), *point))
            .collect())
    }

    // Midsurface: the mid-surface of a thin-walled solid (mitcad#2643).

    /// Records `midsurface(<feature>: <n> walls)` in `specs`. The walls
    /// are the picked pairs (each face must be the body's), else the
    /// body's faces two at a time in their order (an odd last face left
    /// out, unmatched). Each wall is a patch `<feature>:mid(<its first
    /// face>)` as thick as the body's box is in its least direction (1
    /// without a box), so that it follows the body's size.
    fn midsurface(
        &self,
        feature: FeatureUid,
        shape: &MockShape,
        pairs: &[(FaceName, FaceName)],
    ) -> Result<mitcad_model_base::kernel::Midsurface<MockShape>, KernelError> {
        self.offered("midsurface", "midsurface")?;
        self.call("midsurface")?;
        for face in pairs.iter().flat_map(|(a, b)| [a, b]) {
            if !shape.has_face(face) {
                return Err(KernelError::failed(format!("the body has no face {face}")));
            }
        }
        let walls: Vec<(FaceName, FaceName)> = if pairs.is_empty() {
            shape
                .faces
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[first, second]| (first.clone(), second.clone()))
                .collect()
        } else {
            pairs.to_vec()
        };
        if walls.is_empty() {
            return Err(KernelError::failed("no thin wall was found in the body"));
        }
        let unmatched = if pairs.is_empty() && shape.faces.len() % 2 == 1 {
            shape
                .faces
                .last()
                .map(ToString::to_string)
                .into_iter()
                .collect()
        } else {
            Vec::new()
        };
        let thickness = shape
            .bounds
            .map(|b| {
                (0..3)
                    .map(|i| b.max[i] - b.min[i])
                    .fold(f64::INFINITY, f64::min)
            })
            .filter(|t| t.is_finite() && *t > 0.0)
            .unwrap_or(1.0);
        self.specs
            .borrow_mut()
            .push(format!("midsurface({feature}: {} walls)", walls.len()));
        let faces: Vec<FaceName> = walls
            .iter()
            .map(|(first, _)| {
                FaceName::new(feature, "mid", Some(RoleKey::Face(Box::new(first.clone()))))
            })
            .collect();
        let patches = walls
            .iter()
            .zip(&faces)
            .map(
                |((first, second), face)| mitcad_model_base::kernel::MidsurfacePatch {
                    face: face.to_string(),
                    first: vec![first.to_string()],
                    second: vec![second.to_string()],
                    thickness,
                    min_thickness: thickness,
                    max_thickness: thickness,
                    area: 0.0,
                },
            )
            .collect();
        Ok(mitcad_model_base::kernel::Midsurface {
            shape: MockShape {
                history: format!("midsurface({feature},sheet)"),
                faces,
                edges: Vec::new(),
                bounds: shape.bounds,
                parts: Vec::new(),
                prisms: Vec::new(),
            },
            patches,
            unmatched,
            unmatched_pairs: 0,
        })
    }

    // Solid offsets (mitcad#2928): `grow(<body>,<distance>)`, the bounds
    // grown by the distance on every side, the faces as they were.
    fn offset_solid(
        &self,
        _feature: FeatureUid,
        body: &MockShape,
        distance: f64,
    ) -> Result<MockShape, KernelError> {
        self.offered("offset_solid", "solid offsets")?;
        self.call("offset_solid")?;
        if distance.is_nan() || distance <= 0.0 {
            return Err(KernelError::failed(
                "the offset distance must be greater than zero",
            ));
        }
        let grow = |shape: &MockShape| MockShape {
            history: format!("grow({},{})", shape.history, number(distance)),
            bounds: shape.bounds.map(|b| BoundingBox {
                min: b.min.map(|v| v - distance),
                max: b.max.map(|v| v + distance),
            }),
            parts: Vec::new(),
            prisms: Vec::new(),
            ..shape.clone()
        };
        let mut grown = grow(body);
        grown.parts = body.parts.iter().map(grow).collect();
        Ok(grown)
    }

    fn insertion_prism(
        &self,
        _feature: FeatureUid,
        part: &MockShape,
        axis_at: [f64; 3],
        direction: [f64; 3],
        travel: f64,
        from_back: bool,
    ) -> Result<(MockShape, bool), KernelError> {
        self.offered("insertion_prism", "insertion prism")?;
        self.call("insertion_prism")?;
        let exit = std::array::from_fn(|i| axis_at[i] + travel * direction[i]);
        let end = BoundingBox {
            min: exit,
            max: exit,
        };
        let mut slot = part.clone();
        let from = if from_back { "back" } else { "axis" };
        slot.history = format!(
            "insertion_prism({from},{},{})",
            part.history,
            number(travel)
        );
        slot.bounds = Some(slot.bounds.map_or(end, |b| b.union(&end)));
        Ok((slot, !self.insertion_axis_incomplete.get()))
    }

    // What a shape's validity check finds (mitcad#3085): the problems a
    // test gives in `validity_problems`, unsupported without them.
    fn validity_problems(&self, _shape: &MockShape) -> Result<Vec<String>, KernelError> {
        self.offered("validity_problems", "validity problems")?;
        self.call("validity_problems")?;
        self.validity_problems
            .borrow()
            .clone()
            .ok_or(KernelError::Unsupported("validity problems"))
    }

    // Check Geometry (mitcad#3113): a surface body's every face an
    // opening, as `open_boundaries` takes them, named by that face (its
    // bounds' XY perimeter round, closed); a solid has none. A small geometry limit of 1 mm or
    // more makes one small edge of no name (0.5 mm) at the bounds' lower
    // corner, a warning. The limits go to `specs`.
    fn check_geometry(
        &self,
        shape: &MockShape,
        spec: &mitcad_model_base::kernel::GeometryCheckSpec,
    ) -> Result<mitcad_model_base::kernel::GeometryCheckReport, KernelError> {
        self.offered("check_geometry", "the check of a body's geometry")?;
        use mitcad_model_base::kernel::{GeometryCheckReport, GeometryFinding};
        const KINDS: [&str; 13] = [
            "opening",
            "gap",
            "non_manifold_edge",
            "non_manifold_vertex",
            "collapsed_edge",
            "small_edge",
            "collapsed_face",
            "small_face",
            "self_intersecting_face",
            "intersecting_faces",
            "orientation",
            "inside_out",
            "invalid",
        ];
        self.call("check_geometry")?;
        self.specs.borrow_mut().push(format!(
            "check_geometry(gap {}, small {}, intersections {})",
            number(spec.gap),
            number(spec.small),
            spec.intersections
        ));
        let kind = self.body_kind(shape)?;
        if kind == BodyKind::Mesh {
            return Err(KernelError::failed("check geometry: a mesh body"));
        }
        let bounds = shape.bounds.unwrap_or(BoundingBox {
            min: [0.0; 3],
            max: [0.0; 3],
        });
        let mut findings = Vec::new();
        let mut openings = Vec::new();
        if kind == BodyKind::Sheet {
            for face in &shape.faces {
                openings.push(mitcad_model_base::kernel::OpeningName {
                    faces: vec![face.to_string()],
                    index: 0,
                });
                findings.push(GeometryFinding {
                    kind: "opening".to_owned(),
                    severity: "opening".to_owned(),
                    opening: Some(openings.len() - 1),
                    value: 2.0 * (bounds.max[0] - bounds.min[0] + bounds.max[1] - bounds.min[1]),
                    closed: true,
                    at: bounds.min,
                    min: bounds.min,
                    max: bounds.max,
                    ..GeometryFinding::default()
                });
            }
        }
        if spec.small >= 1.0 {
            findings.push(GeometryFinding {
                kind: "small_edge".to_owned(),
                severity: "warning".to_owned(),
                unnamed: 1,
                value: 0.5,
                at: bounds.min,
                min: bounds.min,
                max: bounds.min,
                ..GeometryFinding::default()
            });
        }
        let counts = KINDS
            .iter()
            .map(|word| {
                let found = findings.iter().filter(|f| f.kind == *word).count();
                ((*word).to_owned(), found)
            })
            .collect();
        Ok(GeometryCheckReport {
            solid: kind == BodyKind::Solid,
            valid: true,
            intersections_failed: false,
            faces: shape.faces.len(),
            edges: shape.edges.len(),
            vertices: 0,
            counts,
            findings,
            openings,
        })
    }

    // Gaps between bodies (mitcad#3307): two surface bodies whose placed
    // bounds come within the gap limit, one gap from the point of the
    // first's bounds nearest the second's centre to the second's point
    // nearest that, each side's free edge named by the opening of its first
    // face (as `check_geometry` names it) at its bounds' lower corner. The
    // points in the first body's coordinates undo its translation only (the
    // mock's placements are moves).
    fn check_gaps_between(
        &self,
        bodies: &[(&MockShape, &Transform)],
        spec: &mitcad_model_base::kernel::GeometryCheckSpec,
    ) -> Result<mitcad_model_base::kernel::BodyGapsReport, KernelError> {
        self.offered("check_gaps_between", "gaps between bodies")?;
        use mitcad_model_base::kernel::{BodyGap, BodyGapsReport, FreeEdgeName, GapSide};
        self.call("check_gaps_between")?;
        self.specs
            .borrow_mut()
            .push(format!("check_gaps_between(gap {})", number(spec.gap)));
        let mut report = BodyGapsReport::default();
        let mut placed = Vec::new();
        for (shape, at) in bodies {
            let kind = self.body_kind(shape)?;
            if kind == BodyKind::Mesh {
                return Err(KernelError::failed("check geometry: a mesh body"));
            }
            let openings: Vec<_> = if kind == BodyKind::Sheet {
                shape
                    .faces
                    .iter()
                    .map(|face| mitcad_model_base::kernel::OpeningName {
                        faces: vec![face.to_string()],
                        index: 0,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let bounds = shape.bounds.map(|b| {
                let corners: Vec<[f64; 3]> = b.corners().map(|c| at.apply_point(c)).collect();
                let low: [f64; 3] = std::array::from_fn(|k| {
                    corners.iter().map(|c| c[k]).fold(f64::INFINITY, f64::min)
                });
                let high: [f64; 3] = std::array::from_fn(|k| {
                    corners
                        .iter()
                        .map(|c| c[k])
                        .fold(f64::NEG_INFINITY, f64::max)
                });
                (b.min, low, high)
            });
            placed.push((!openings.is_empty(), bounds));
            report.openings.push(openings);
        }
        let clamp = |p: [f64; 3], low: [f64; 3], high: [f64; 3]| -> [f64; 3] {
            std::array::from_fn(|k| p[k].clamp(low[k], high[k]))
        };
        for (i, first) in placed.iter().enumerate() {
            let (true, Some((own_i, low_i, high_i))) = *first else {
                continue;
            };
            for (j, second) in placed.iter().enumerate().skip(i + 1) {
                let (true, Some((own_j, low_j, high_j))) = *second else {
                    continue;
                };
                let centre: [f64; 3] = std::array::from_fn(|k| (low_j[k] + high_j[k]) / 2.0);
                let from = clamp(centre, low_i, high_i);
                let to = clamp(from, low_j, high_j);
                let value = (0..3)
                    .map(|k| (to[k] - from[k]).powi(2))
                    .sum::<f64>()
                    .sqrt();
                if value > spec.gap {
                    continue;
                }
                let side = |body: usize, own: [f64; 3]| GapSide {
                    body,
                    free_edges: vec![FreeEdgeName {
                        opening: 0,
                        at: own,
                    }],
                    ..GapSide::default()
                };
                let back = |p: [f64; 3]| -> [f64; 3] {
                    std::array::from_fn(|k| p[k] - bodies[i].1.translation[k])
                };
                report.gaps.push(BodyGap {
                    sides: [side(i, own_i), side(j, own_j)],
                    value,
                    largest: value,
                    from,
                    to,
                    from_in_first: back(from),
                    to_in_first: back(to),
                    min: std::array::from_fn(|k| from[k].min(to[k])),
                    max: std::array::from_fn(|k| from[k].max(to[k])),
                });
            }
        }
        report.found = report.gaps.len();
        Ok(report)
    }

    // Separate pieces of a body (mitcad#3208): a shape of several solids
    // gives its solids (`parts`); another its faces grouped by the edges
    // between them, each group `piece(<k>,<shape>)` with the shape's
    // bounds; a shape without faces none.
    fn connected_pieces(&self, shape: &MockShape) -> Result<Vec<MockShape>, KernelError> {
        self.offered("connected_pieces", "the separate pieces of a body")?;
        self.call("connected_pieces")?;
        if !shape.parts.is_empty() {
            return Ok(shape.parts.clone());
        }
        let count = shape.faces.len();
        let mut group: Vec<usize> = (0..count).collect();
        fn root(group: &mut [usize], mut i: usize) -> usize {
            while group[i] != i {
                group[i] = group[group[i]];
                i = group[i];
            }
            i
        }
        for (a, b) in &shape.edges {
            let (Some(i), Some(j)) = (
                shape.faces.iter().position(|f| f == a),
                shape.faces.iter().position(|f| f == b),
            ) else {
                continue;
            };
            let (ri, rj) = (root(&mut group, i), root(&mut group, j));
            group[ri.max(rj)] = ri.min(rj);
        }
        let mut roots: Vec<usize> = Vec::new();
        for i in 0..count {
            let r = root(&mut group, i);
            if !roots.contains(&r) {
                roots.push(r);
            }
        }
        if roots.len() <= 1 {
            return Ok(if count == 0 {
                Vec::new()
            } else {
                vec![shape.clone()]
            });
        }
        Ok(roots
            .iter()
            .enumerate()
            .map(|(k, r)| {
                let faces: Vec<FaceName> = (0..count)
                    .filter(|i| root(&mut group, *i) == *r)
                    .map(|i| shape.faces[i].clone())
                    .collect();
                let edges = shape
                    .edges
                    .iter()
                    .filter(|(a, b)| faces.contains(a) && faces.contains(b))
                    .cloned()
                    .collect();
                MockShape {
                    history: format!("piece({k},{})", shape.history),
                    faces,
                    edges,
                    bounds: shape.bounds,
                    parts: Vec::new(),
                    prisms: Vec::new(),
                }
            })
            .collect())
    }

    // Profile offsets of a solid Extrude or Revolve (mitcad#3211;
    // profile_offset.rs).
    fn offset_regions(
        &self,
        _frame: &mitcad_model_base::profile::SketchFrame,
        regions: &[mitcad_model_base::profile::ProfileRegion],
        distance: f64,
    ) -> Result<Vec<mitcad_model_base::profile::ProfileRegion>, KernelError> {
        self.offered("offset_regions", "profile offsets")?;
        self.call("offset_regions")?;
        let offset = profile_offset::offset_regions(regions, distance);
        // What came out: each region's loops, a line `L`, a circle or an
        // arc by its radius (`C8`, `A3`).
        let summary = match &offset {
            Ok(offset) => offset
                .iter()
                .map(profile_offset::summary)
                .collect::<Vec<_>>()
                .join("; "),
            Err(error) => error.to_string(),
        };
        self.specs
            .borrow_mut()
            .push(format!("offset_regions {}: {summary}", number(distance)));
        offset
    }

    // Reference collections (mitcad#3360): copies of edges are a shape
    // without faces, `curves(<count>,<shape>)` with the shape's bounds;
    // a shape's free curves are the counts its history holds. A named
    // copy (mitcad#3441) is the edge `(<curve>, <curve>)`, the pair of its
    // own name, which transforms rename as they rename faces.
    fn edge_copies(
        &self,
        shape: &MockShape,
        edges: &[EdgeName],
        curves: &[FaceName],
    ) -> Result<MockShape, KernelError> {
        self.offered("edge_copies", "copies of edges")?;
        self.call("edge_copies")?;
        if edges.is_empty() {
            return Err(KernelError::failed("copies of edges: no edges are given"));
        }
        if !curves.is_empty() && curves.len() != edges.len() {
            return Err(KernelError::failed(
                "copies of edges: a name for each copy is needed",
            ));
        }
        for edge in edges {
            if self.count_edges(shape, edge) != 1 {
                return Err(KernelError::failed(format!(
                    "copies of edges: {edge} is not one edge of the body"
                )));
            }
        }
        Ok(MockShape {
            history: format!("curves({},{})", edges.len(), shape.history),
            faces: Vec::new(),
            edges: curves.iter().map(|c| (c.clone(), c.clone())).collect(),
            bounds: shape.bounds,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    fn free_curve_count(&self, shape: &MockShape) -> Result<usize, KernelError> {
        self.offered("free_curve_count", "free curves")?;
        Ok(mock_free_curve_count(&shape.history))
    }

    // A shape's free curves (mitcad#3475) are its edges `(<c>, <c>)` whose
    // `<c>` is none of its faces, in edge order; an imported one without a
    // name of its own is `<F>:import_curve(<k>)` (`read_mock_brep`).
    fn free_curve_names(&self, shape: &MockShape) -> Result<Vec<Option<FaceName>>, KernelError> {
        self.offered("free_curve_names", "names of free curves")?;
        self.call("free_curve_names")?;
        Ok(mock_free_curves(shape)
            .into_iter()
            .map(|i| {
                let curve = &shape.edges[i].0;
                (curve.role != MOCK_IMPORTED_CURVE).then(|| curve.clone())
            })
            .collect())
    }

    fn with_free_curve_names(
        &self,
        shape: &MockShape,
        curves: &[Option<FaceName>],
    ) -> Result<MockShape, KernelError> {
        self.offered("with_free_curve_names", "names of free curves")?;
        self.call("with_free_curve_names")?;
        let free = mock_free_curves(shape);
        if free.len() != curves.len() {
            return Err(KernelError::failed(format!(
                "names of free curves: the body has {} free curves, {} names are given",
                free.len(),
                curves.len()
            )));
        }
        let mut named = shape.clone();
        for (i, curve) in free.into_iter().zip(curves) {
            if let Some(curve) = curve {
                named.edges[i] = (curve.clone(), curve.clone());
            }
        }
        Ok(named)
    }

    // Curves on faces (mitcad#3532).

    /// Records `curve_on_face <face> through <n> points: <x,y,z;...>` and
    /// gives the polyline through the points as a B-spline of degree 1. A
    /// point outside the shape's box (by more than 1e-6) stands for a
    /// curve that leaves the face: refused as the real kernel refuses it.
    fn curve_on_face(
        &self,
        shape: &MockShape,
        face: &FaceName,
        points: &[[f64; 3]],
    ) -> Result<mitcad_model_base::kernel::Curve3, KernelError> {
        self.offered("curve_on_face", "curves on faces")?;
        self.call("curve_on_face")?;
        if !shape.has_face(face) {
            return Err(KernelError::failed(format!("the body has no face {face}")));
        }
        let listed: Vec<String> = points
            .iter()
            .map(|p| format!("{},{},{}", p[0], p[1], p[2]))
            .collect();
        self.specs.borrow_mut().push(format!(
            "curve_on_face {face} through {} points: {}",
            points.len(),
            listed.join(";")
        ));
        if points.len() < 2 {
            return Err(KernelError::failed(
                "a curve on a face needs at least two points",
            ));
        }
        if let Some(bounds) = shape.bounds
            && points
                .iter()
                .any(|p| (0..3).any(|k| p[k] < bounds.min[k] - 1e-6 || p[k] > bounds.max[k] + 1e-6))
        {
            return Err(KernelError::failed(
                "the curve leaves the face between its points: it would cross a hole or the \
                 face's boundary; move or add points so that it stays on the face",
            ));
        }
        Ok(mock_polyline_spline(points))
    }

    /// Records `offset_curve_on_face <face> <distance> from <n> pieces` and
    /// gives the line from the source's start to its end moved `distance`
    /// to the left of that chord in the XY plane (seen from +Z). A line
    /// that leaves the shape's box (by more than 1e-6) is refused as an
    /// offset off the face.
    fn offset_curve_on_face(
        &self,
        shape: &MockShape,
        face: &FaceName,
        source: &[mitcad_model_base::sweeps::PathCurve],
        distance: f64,
    ) -> Result<Vec<mitcad_model_base::kernel::Curve3>, KernelError> {
        self.offered("offset_curve_on_face", "offset curves on faces")?;
        use mitcad_model_base::curves::curve_ends;
        use mitcad_vec3::{add, cross, scale, sub, unit};
        self.call("offset_curve_on_face")?;
        if !shape.has_face(face) {
            return Err(KernelError::failed(format!("the body has no face {face}")));
        }
        self.specs.borrow_mut().push(format!(
            "offset_curve_on_face {face} {distance} from {} pieces",
            source.len()
        ));
        let start = source
            .first()
            .and_then(|p| curve_ends(&p.curve))
            .map(|(s, _)| s);
        let end = source
            .last()
            .and_then(|p| curve_ends(&p.curve))
            .map(|(_, e)| e);
        let (Some(start), Some(end)) = (start, end) else {
            return Err(KernelError::Unsupported(
                "mock offset curves of closed sources",
            ));
        };
        let left = unit(cross([0.0, 0.0, 1.0], sub(end, start))).ok_or(
            KernelError::Unsupported("mock offset curves of sources along Z"),
        )?;
        let (start, end) = (
            add(start, scale(left, distance)),
            add(end, scale(left, distance)),
        );
        if let Some(bounds) = shape.bounds
            && [start, end]
                .iter()
                .any(|p| (0..3).any(|k| p[k] < bounds.min[k] - 1e-6 || p[k] > bounds.max[k] + 1e-6))
        {
            return Err(KernelError::failed(
                "the offset runs off the face: the face cannot hold the curve at that distance",
            ));
        }
        Ok(vec![mitcad_model_base::kernel::Curve3::Line { start, end }])
    }

    // Curves on faces with held ends (mitcad#4145).

    /// Records `curve_on_face_with_ends <face> through <n> points:
    /// <x,y,z;...>; start <hold>; end <hold>`, each hold `free`, `point`,
    /// `tangent <x,y,z>` or `curvature <x,y,z> <x,y,z>` (the direction,
    /// then the curvature vector), and gives the polyline through the
    /// points as [`Kernel::curve_on_face`] does. A held end outside the
    /// shape's box (by more than 1e-6) stands for a point off the face, and
    /// a direction along Z for one square to the face (the mock's faces are
    /// read as lying flat): refused as the real kernel refuses them.
    fn curve_on_face_with_ends(
        &self,
        shape: &MockShape,
        face: &FaceName,
        points: &[[f64; 3]],
        ends: &[mitcad_model_base::kernel::FaceCurveEnd; 2],
    ) -> Result<mitcad_model_base::kernel::Curve3, KernelError> {
        self.offered("curve_on_face_with_ends", "held ends of curves on faces")?;
        use mitcad_model_base::kernel::FaceCurveHold;
        self.call("curve_on_face_with_ends")?;
        if !shape.has_face(face) {
            return Err(KernelError::failed(format!("the body has no face {face}")));
        }
        // Without a sign on zero: -0 written as 0.
        let xyz = |p: &[f64; 3]| format!("{},{},{}", p[0] + 0.0, p[1] + 0.0, p[2] + 0.0);
        let hold = |end: &mitcad_model_base::kernel::FaceCurveEnd| match end.hold {
            FaceCurveHold::Free => "free".to_owned(),
            FaceCurveHold::Point => "point".to_owned(),
            FaceCurveHold::Tangent => format!("tangent {}", xyz(&end.tangent)),
            FaceCurveHold::Curvature => {
                format!("curvature {} {}", xyz(&end.tangent), xyz(&end.curvature))
            }
        };
        let listed: Vec<String> = points.iter().map(xyz).collect();
        self.specs.borrow_mut().push(format!(
            "curve_on_face_with_ends {face} through {} points: {}; start {}; end {}",
            points.len(),
            listed.join(";"),
            hold(&ends[0]),
            hold(&ends[1])
        ));
        if points.len() < 2 {
            return Err(KernelError::failed(
                "a curve on a face needs at least two points",
            ));
        }
        let outside = |p: &[f64; 3]| {
            shape.bounds.is_some_and(|bounds| {
                (0..3).any(|k| p[k] < bounds.min[k] - 1e-6 || p[k] > bounds.max[k] + 1e-6)
            })
        };
        for (end, point) in ends.iter().zip([&points[0], &points[points.len() - 1]]) {
            if end.hold == FaceCurveHold::Free {
                continue;
            }
            if outside(point) {
                return Err(KernelError::failed(
                    "an end of the curve on the face is held at a point off the face: the face \
                     cannot hold it there",
                ));
            }
            if matches!(end.hold, FaceCurveHold::Tangent | FaceCurveHold::Curvature)
                && end.tangent[0].hypot(end.tangent[1]) <= 1e-9
            {
                return Err(KernelError::failed(
                    "the direction an end of the curve on the face takes stands square to the \
                     face: the face cannot hold the curve in that direction",
                ));
            }
        }
        if points.iter().any(outside) {
            return Err(KernelError::failed(
                "the curve leaves the face between its points: it would cross a hole or the \
                 face's boundary; move or add points so that it stays on the face",
            ));
        }
        Ok(mock_polyline_spline(points))
    }

    // Free curves of given geometry (mitcad#3540): a shape without faces,
    // `curves(<count>,free)`, the curves kept in `free_curve_inputs`.
    fn free_curves(
        &self,
        curves: &[mitcad_model_base::kernel::Curve3],
    ) -> Result<MockShape, KernelError> {
        self.offered("free_curves", "free curves of given geometry")?;
        self.call("free_curves")?;
        if curves.is_empty() {
            return Err(KernelError::failed("free curves: no curves are given"));
        }
        if curves
            .iter()
            .any(|c| matches!(c, mitcad_model_base::kernel::Curve3::Point(_)))
        {
            return Err(KernelError::failed("free curves: a point is not a curve"));
        }
        self.free_curve_inputs.borrow_mut().push(curves.to_vec());
        // One line, circle or arc to be measured (mitcad#6968,
        // `measures_selections`): its box, and an edge of its geometry that
        // `with_free_curve_names` names.
        if self.measures_selections.get()
            && let [curve] = curves
            && let Some(edge) = mock_open_edge(curve)
        {
            let mut copies = self.free_edge_copies.borrow_mut();
            let history = format!("curves(1,free) {}", copies.len());
            copies.insert(history.clone(), edge.geometry);
            let unnamed = FaceName::new(FeatureUid(0), "free_curve", None);
            return Ok(MockShape {
                history,
                faces: Vec::new(),
                edges: vec![(unnamed.clone(), unnamed)],
                bounds: points_box(&edge.points),
                parts: Vec::new(),
                prisms: Vec::new(),
            });
        }
        Ok(MockShape {
            history: format!("curves({},free)", curves.len()),
            faces: Vec::new(),
            edges: Vec::new(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    // Extend up to an object (mitcad#3666).

    /// The body with its faces, its history marked extended; the target
    /// described: "curves" and their count, "face <name>", "body" or
    /// "plane <normal>".
    fn extend_surface_to(
        &self,
        body: &MockShape,
        edges: &[EdgeName],
        openings: &[mitcad_model_base::surface_modelling::OpeningEdges<'_>],
        target: &mitcad_model_base::surface_modelling::ExtendTarget<'_, MockShape>,
        mode: mitcad_model_base::surface_modelling::ExtendMode,
    ) -> Result<MockShape, KernelError> {
        self.offered("extend_surface_to", "surface extensions up to an object")?;
        use mitcad_model_base::surface_modelling::ExtendTarget;
        self.call("extend_surface_to")?;
        for edge in edges {
            if body.matching_edges(edge).is_empty() {
                return Err(KernelError::failed(format!("the body has no edge {edge}")));
            }
        }
        let target = match target {
            ExtendTarget::Curves(curves) => format!("{} curves", curves.len()),
            ExtendTarget::Faces { shape, faces } => match faces {
                [] => "body".to_owned(),
                _ => {
                    for face in *faces {
                        if !shape.has_face(face) {
                            return Err(KernelError::failed(format!(
                                "the target has no face {face}"
                            )));
                        }
                    }
                    let names: Vec<String> = faces.iter().map(ToString::to_string).collect();
                    format!("face {}", names.join(" "))
                }
            },
            ExtendTarget::Plane { normal, .. } => format!(
                "plane {} {} {}",
                number(normal[0]),
                number(normal[1]),
                number(normal[2])
            ),
        };
        self.specs.borrow_mut().push(format!(
            "extend_surface_to({} edges, {} openings, {target}, {})",
            edges.len(),
            openings.len(),
            mode.as_str()
        ));
        let mut extended = body.clone();
        extended.history = format!("extend({},sheet)", body.history);
        Ok(extended)
    }

    // Symmetry Check (mitcad#3867).

    /// Each face on the side of the bounding box that
    /// [`Kernel::triangle_mesh_faces`] puts it on (side `i` of -Z, +Z, -Y,
    /// +Y, -X, +X for face `i` modulo 6), sampled on a grid of 21 x 21
    /// points, each mirrored in the plane and measured from the box's
    /// surface: symmetric when every sample is within the tolerance, unique
    /// when none is, asymmetric otherwise; every face symmetric without
    /// bounds. A compound ([`Kernel::compound`], mitcad#5446): each solid's faces on
    /// its own box, measured from the nearest surface of the solids' boxes.
    /// A tolerance that is not positive and finite is an error, as is the
    /// call when `fail` has "symmetry_faces".
    fn symmetry_faces(
        &self,
        shape: &MockShape,
        origin: [f64; 3],
        normal: [f64; 3],
        tolerance: f64,
    ) -> Result<Vec<mitcad_model_base::kernel::FaceSymmetry>, KernelError> {
        self.offered("symmetry_faces", "symmetry check")?;
        use mitcad_model_base::kernel::{FaceSymmetry, SymmetryClass};
        self.call("symmetry_faces")?;
        if self.symmetry_undecided.borrow().iter().any(|m| {
            let along: f64 = m.iter().zip(&normal).map(|(a, b)| a * b).sum();
            let sizes = m.iter().map(|c| c * c).sum::<f64>().sqrt()
                * normal.iter().map(|c| c * c).sum::<f64>().sqrt();
            sizes > 0.0 && (along.abs() - sizes).abs() <= 1e-9 * sizes
        }) {
            return Err(KernelError::failed(
                "the check could not establish whether a face's mirror image lies within the \
                 tolerance of the body",
            ));
        }
        if !(tolerance > 0.0 && tolerance.is_finite()) {
            return Err(KernelError::failed(
                "the tolerance must be a length greater than zero",
            ));
        }
        let length = normal.iter().map(|c| c * c).sum::<f64>().sqrt();
        if !(length > 0.0 && length.is_finite()) {
            return Err(KernelError::failed("the plane of symmetry has no normal"));
        }
        let n = normal.map(|c| c / length);
        // A compound of several solids (mitcad#5446, a mirrored
        // component's bodies together): each solid's faces on its own box,
        // measured from the nearest of the solids' boxes.
        let parts: Vec<&MockShape> = shape.parts.iter().collect();
        if shape.history.starts_with("compound(")
            && !parts.is_empty()
            && parts.iter().all(|p| p.bounds.is_some())
            && parts.iter().map(|p| p.faces.len()).sum::<usize>() == shape.faces.len()
        {
            let boxes: Vec<BoundingBox> = parts.iter().filter_map(|p| p.bounds).collect();
            let mut classes = Vec::with_capacity(shape.faces.len());
            for (part, b) in parts.iter().zip(&boxes) {
                for local in 0..part.faces.len() {
                    let class = mock_face_symmetry(b, local, &boxes, origin, n, tolerance);
                    classes.push(FaceSymmetry {
                        face: classes.len(),
                        class,
                    });
                }
            }
            return Ok(classes);
        }
        let Some(b) = shape.bounds else {
            return Ok((0..shape.faces.len())
                .map(|face| FaceSymmetry {
                    face,
                    class: SymmetryClass::Symmetric,
                })
                .collect());
        };
        Ok((0..shape.faces.len())
            .map(|face| FaceSymmetry {
                face,
                class: mock_face_symmetry(&b, face, &[b], origin, n, tolerance),
            })
            .collect())
    }

    /// The planes by [`Kernel::symmetry_faces`] in turn (a plane it fails
    /// about is passed over), or none within the limit with
    /// `symmetry_runs_out`; counted as "symmetric_plane".
    fn symmetric_plane(
        &self,
        shape: &MockShape,
        origin: [f64; 3],
        normals: &[[f64; 3]],
        tolerance: f64,
    ) -> Result<mitcad_model_base::kernel::SymmetricPlane, KernelError> {
        self.offered("symmetric_plane", "symmetry test")?;
        use mitcad_model_base::kernel::{SymmetricPlane, SymmetryClass};
        self.call("symmetric_plane")?;
        let mut found = SymmetricPlane::default();
        if self.symmetry_runs_out.get() {
            found.ran_out = true;
            return Ok(found);
        }
        for (i, normal) in normals.iter().enumerate() {
            let Ok(faces) = self.symmetry_faces(shape, origin, *normal, tolerance) else {
                continue;
            };
            found.tested = true;
            if faces.iter().all(|f| f.class == SymmetryClass::Symmetric) {
                found.plane = Some(i);
                break;
            }
        }
        Ok(found)
    }

    /// A planar face's (by [`Kernel::face_geometry`]) centroid: the middle
    /// of the bounding box moved onto its plane; another face's: the middle
    /// of the box side [`Kernel::triangle_mesh_faces`] puts it on. An error
    /// for a face the shape lacks.
    fn face_centroid(&self, shape: &MockShape, face: &FaceName) -> Result<[f64; 3], KernelError> {
        self.offered("face_centroid", "face centroids")?;
        self.call("face_centroid")?;
        let index = shape
            .faces
            .iter()
            .position(|f| f.matches(face))
            .ok_or_else(|| KernelError::failed(format!("the body has no face {face}")))?;
        let b = shape.bounds.ok_or(KernelError::failed("no bounds"))?;
        let middle: [f64; 3] = std::array::from_fn(|k| (b.min[k] + b.max[k]) / 2.0);
        if let Ok(SurfaceGeometry::Plane { origin, normal }) = self.face_geometry(shape, face) {
            let length = normal.iter().map(|c| c * c).sum::<f64>().sqrt();
            if length > 0.0 {
                let n = normal.map(|c| c / length);
                let along: f64 = (0..3).map(|k| (middle[k] - origin[k]) * n[k]).sum();
                return Ok(std::array::from_fn(|k| middle[k] - along * n[k]));
            }
        }
        let side = index % 6;
        let axis = 2 - side / 2;
        let mut at = middle;
        at[axis] = if side % 2 == 1 {
            b.max[axis]
        } else {
            b.min[axis]
        };
        Ok(at)
    }

    // Vertex chamfers (mitcad#3943): the spec recorded as
    // `vertex_chamfer <feature> <vertex>=<distance>` or
    // `<vertex>=[<edge>:<distance>, …]` per corner, `; ` between them; a
    // vertex whose faces the body lacks, or an edge not between two of the
    // vertex's faces, is refused; each corner adds its face
    // `<feature>:vertex(<vertex>)`, meeting the vertex's faces.
    fn vertex_chamfer(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        corners: &[mitcad_model_base::kernel::VertexChamfer<'_>],
    ) -> Result<MockShape, KernelError> {
        self.offered("vertex_chamfer", "vertex chamfer")?;
        use mitcad_model_base::kernel::VertexChamferDistances;
        self.call("vertex_chamfer")?;
        let mut spec = Vec::new();
        let mut shape = MockShape {
            history: format!("vertex_chamfer({})", body.history),
            ..body.clone()
        };
        for corner in corners {
            let faces = corner.vertex.faces();
            if !faces.iter().all(|f| body.has_face(f)) {
                return Err(KernelError::failed(format!(
                    "the body has no vertex {}",
                    corner.vertex
                )));
            }
            let size = match corner.distances {
                VertexChamferDistances::Equal(distance) => number(distance),
                VertexChamferDistances::Edges(edges) => {
                    let mut listed = Vec::new();
                    for (edge, distance) in edges {
                        let [a, b] = edge.faces();
                        let at_vertex = |x: &FaceName| faces.iter().any(|f| x.matches(f));
                        if body.matching_edges(edge).is_empty() || !at_vertex(a) || !at_vertex(b) {
                            return Err(KernelError::failed(format!(
                                "edge {edge} is not an edge at vertex {}",
                                corner.vertex
                            )));
                        }
                        listed.push(format!("{edge}:{}", number(*distance)));
                    }
                    format!("[{}]", listed.join(", "))
                }
            };
            spec.push(format!("{}={size}", corner.vertex));
            let face = FaceName::new(
                feature,
                "vertex",
                Some(RoleKey::Vertex(Box::new(corner.vertex.clone()))),
            );
            for neighbour in faces {
                shape.edges.push((face.clone(), neighbour.clone()));
            }
            shape.faces.push(face);
        }
        self.specs
            .borrow_mut()
            .push(format!("vertex_chamfer {feature} {}", spec.join("; ")));
        Ok(shape)
    }

    // Setback distances per corner (mitcad#3952): a corner is where three
    // faces of the body meet pairwise in dressed edges; its worked-out
    // setback 1.5 times the largest constant radius (1 mm without one), a
    // blend corner's twice the largest equal distance. The history records
    // the listed setbacks: `fillet(…,setbacks V{…}=8)`. The geometry's
    // refusals of a listed setback (mitcad#4000), as `with_setbacks` says,
    // are placed at its vertex.

    fn fillet_with_setbacks(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        sets: &[FilletSet<'_>],
        rolling_ball_corners: bool,
        setbacks: &[mitcad_model_base::kernel::CornerSetback],
    ) -> Result<MockShape, KernelError> {
        self.offered(
            "fillet_with_setbacks",
            "setback distances of fillet corners",
        )?;
        let corners = self.fillet_setback_corners(body, sets, rolling_ball_corners)?;
        let mut shape = self.fillet(feature, body, sets, rolling_ball_corners)?;
        shape.history = with_setbacks(&shape.history, body, &corners, 1.5, setbacks)?;
        Ok(shape)
    }

    fn chamfer_with_setbacks(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        sets: &[Chamfer<'_>],
        corner: ChamferCorner,
        setbacks: &[mitcad_model_base::kernel::CornerSetback],
    ) -> Result<MockShape, KernelError> {
        self.offered(
            "chamfer_with_setbacks",
            "setback distances of chamfer corners",
        )?;
        let corners = self.chamfer_setback_corners(body, sets, corner)?;
        let mut shape = self.chamfer(feature, body, sets, corner)?;
        shape.history = with_setbacks(&shape.history, body, &corners, 2.0, setbacks)?;
        Ok(shape)
    }

    fn fillet_setback_corners(
        &self,
        body: &MockShape,
        sets: &[FilletSet<'_>],
        rolling_ball_corners: bool,
    ) -> Result<Vec<mitcad_model_base::kernel::CornerSetback>, KernelError> {
        self.offered(
            "fillet_setback_corners",
            "setback distances of fillet corners",
        )?;
        if rolling_ball_corners && !sets.iter().any(|s| s.curvature) {
            return Ok(Vec::new());
        }
        let largest = sets
            .iter()
            .filter_map(|s| match s.size {
                FilletSize::Constant { radius } => Some(radius),
                _ => None,
            })
            .fold(0.0_f64, f64::max);
        let largest = if largest > 0.0 { largest } else { 1.0 };
        let edges = set_edges(body, sets.iter().map(|s| (s.edges, s.faces)));
        Ok(mock_corners(body, &edges, 1.5 * largest))
    }

    fn chamfer_setback_corners(
        &self,
        body: &MockShape,
        sets: &[Chamfer<'_>],
        corner: ChamferCorner,
    ) -> Result<Vec<mitcad_model_base::kernel::CornerSetback>, KernelError> {
        self.offered(
            "chamfer_setback_corners",
            "setback distances of chamfer corners",
        )?;
        if corner != ChamferCorner::Blend {
            return Ok(Vec::new());
        }
        let largest = sets
            .iter()
            .filter_map(|s| match s.size {
                mitcad_model_base::kernel::ChamferSize::EqualDistance { distance } => {
                    Some(distance)
                }
                _ => None,
            })
            .fold(0.0_f64, f64::max);
        let largest = if largest > 0.0 { largest } else { 1.0 };
        let edges = set_edges(body, sets.iter().map(|s| (s.edges, s.faces)));
        Ok(mock_corners(body, &edges, 2.0 * largest))
    }

    // Faces laid flat (mitcad#4131): by `face_developments` and
    // `face_bendings`.
    fn face_development(
        &self,
        shape: &MockShape,
        face: &FaceName,
    ) -> Result<mitcad_model_base::sheet_charts::SheetFaceDevelopment, KernelError> {
        self.offered("face_development", "faces laid flat")?;
        if !shape.has_face(face) {
            return Err(KernelError::failed("the body has no such face"));
        }
        self.face_developments
            .borrow()
            .get(&face.to_string())
            .cloned()
            .ok_or_else(|| KernelError::failed("the face is not a cylinder or a cone"))
    }

    fn face_bending(
        &self,
        shape: &MockShape,
        face: &FaceName,
    ) -> Result<mitcad_model_base::sheet_charts::FaceBending, KernelError> {
        self.offered("face_bending", "the bending of faces")?;
        let gaussian = self
            .face_bendings
            .borrow()
            .get(&face.to_string())
            .copied()
            .filter(|_| shape.has_face(face));
        gaussian
            .map(|gaussian| mitcad_model_base::sheet_charts::FaceBending {
                gaussian,
                size: 10.0,
            })
            .ok_or(KernelError::Unsupported("the bending of faces"))
    }

    // Sketches on general cones and cylinders (mitcad#4290).

    /// The straight lines `face_rulings` holds for the face, if the shape
    /// has it; unsupported for other faces.
    fn face_rulings(
        &self,
        shape: &MockShape,
        face: &FaceName,
    ) -> Result<mitcad_model_base::kernel::FaceRulings, KernelError> {
        self.offered("face_rulings", "the straight lines of faces")?;
        self.face_rulings
            .borrow()
            .get(&face.to_string())
            .filter(|_| shape.has_face(face))
            .cloned()
            .ok_or(KernelError::Unsupported("the straight lines of faces"))
    }

    /// A body of the faces an extrusion of the regions names
    /// (`<feature>:side(<curve>)`, `start(<region>)`, `end(<region>)`),
    /// history `face_emboss(<feature>)`; the spec described in `specs`
    /// (`face_emboss F4 face F2:side(c1) offset 1.5 regions r{c1}:
    /// c1[c4,c2]>c2[c1,c3]…`, ` tapered` at the end with tops), its
    /// regions kept in `face_embossed`.
    fn face_emboss(
        &self,
        spec: &mitcad_model_base::kernel::FaceEmbossSpec<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        self.offered("face_emboss", "profiles raised on a face")?;
        self.call("face_emboss")?;
        let regions: Vec<String> = spec
            .regions
            .iter()
            .map(|region| {
                let loops: Vec<String> = region
                    .loops
                    .iter()
                    .map(|curves| {
                        curves
                            .iter()
                            .map(|c| c.name.as_str())
                            .collect::<Vec<_>>()
                            .join(">")
                    })
                    .collect();
                format!("{}: {}", region.key, loops.join(" | "))
            })
            .collect();
        // A taper's tops (mitcad#4312) said at the end.
        let tapered = if spec.regions.iter().any(|r| !r.tops.is_empty()) {
            " tapered"
        } else {
            ""
        };
        self.specs.borrow_mut().push(format!(
            "face_emboss {} face {} offset {} regions {}{tapered}",
            spec.feature,
            spec.face,
            number(spec.offset),
            regions.join("; ")
        ));
        self.face_embossed.borrow_mut().push((
            spec.feature.to_string(),
            spec.regions.to_vec(),
            spec.offset,
        ));
        let mut faces = Vec::new();
        for region in spec.regions {
            for curve in region.loops.iter().flatten() {
                faces.extend(
                    format!("{}:side({})", spec.feature, curve.name)
                        .parse::<FaceName>()
                        .ok(),
                );
            }
            for role in ["start", "end"] {
                faces.extend(
                    format!("{}:{role}({})", spec.feature, region.key)
                        .parse::<FaceName>()
                        .ok(),
                );
            }
        }
        Ok(MockShape {
            history: format!("face_emboss({})", spec.feature),
            faces,
            edges: Vec::new(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    /// A surface body of the bands `<feature>:band(<name>)`, history
    /// `ruled_bands(<feature>:<names>)`; the spec described in `specs`
    /// (`ruled_bands F5 c3 c4`).
    fn ruled_bands(
        &self,
        feature: FeatureUid,
        bands: &[mitcad_model_base::kernel::RuledBand],
    ) -> Result<MockShape, KernelError> {
        self.offered("ruled_bands", "ruled bands")?;
        self.call("ruled_bands")?;
        let names: Vec<&str> = bands.iter().map(|b| b.name.as_str()).collect();
        self.specs
            .borrow_mut()
            .push(format!("ruled_bands {feature} {}", names.join(" ")));
        let faces = names
            .iter()
            .filter_map(|name| format!("{feature}:band({name})").parse::<FaceName>().ok())
            .collect();
        Ok(MockShape {
            history: format!("ruled_bands({feature}:{})", names.join(",")),
            faces,
            edges: Vec::new(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    // Curves across several faces (mitcad#4640).

    /// Records `curve_on_faces <face>+<face>… through <n> points:
    /// <x,y,z;...>; start <hold>; end <hold>`, the holds as
    /// [`Kernel::curve_on_face_with_ends`] records them, and gives the
    /// polyline through the points. Faces that are not joined into one
    /// through the shape's `edges` are refused as the real kernel refuses
    /// them, and a point outside the shape's box (by more than 1e-6) as a
    /// curve that leaves the faces.
    fn curve_on_faces(
        &self,
        shape: &MockShape,
        faces: &[FaceName],
        points: &[[f64; 3]],
        ends: &[mitcad_model_base::kernel::FaceCurveEnd; 2],
    ) -> Result<mitcad_model_base::kernel::Curve3, KernelError> {
        self.offered("curve_on_faces", "curves on several faces")?;
        use mitcad_model_base::kernel::FaceCurveHold;
        self.call("curve_on_faces")?;
        if faces.is_empty() {
            return Err(KernelError::failed("a curve on faces needs a face"));
        }
        if let Some(face) = faces.iter().find(|f| !shape.has_face(f)) {
            return Err(KernelError::failed(format!("the body has no face {face}")));
        }
        // Without a sign on zero: -0 written as 0.
        let xyz = |p: &[f64; 3]| format!("{},{},{}", p[0] + 0.0, p[1] + 0.0, p[2] + 0.0);
        let hold = |end: &mitcad_model_base::kernel::FaceCurveEnd| match end.hold {
            FaceCurveHold::Free => "free".to_owned(),
            FaceCurveHold::Point => "point".to_owned(),
            FaceCurveHold::Tangent => format!("tangent {}", xyz(&end.tangent)),
            FaceCurveHold::Curvature => {
                format!("curvature {} {}", xyz(&end.tangent), xyz(&end.curvature))
            }
        };
        let names: Vec<String> = faces.iter().map(ToString::to_string).collect();
        let listed: Vec<String> = points.iter().map(xyz).collect();
        self.specs.borrow_mut().push(format!(
            "curve_on_faces {} through {} points: {}; start {}; end {}",
            names.join("+"),
            points.len(),
            listed.join(";"),
            hold(&ends[0]),
            hold(&ends[1])
        ));
        if points.len() < 2 {
            return Err(KernelError::failed(
                "a curve on a face needs at least two points",
            ));
        }
        // Joined into one through the edges they share.
        let meet = |a: &FaceName, b: &FaceName| {
            shape
                .edges
                .iter()
                .any(|(x, y)| (x.matches(a) && y.matches(b)) || (x.matches(b) && y.matches(a)))
        };
        let mut reached = vec![false; faces.len()];
        reached[0] = true;
        let mut todo = vec![0];
        while let Some(a) = todo.pop() {
            for (b, face) in faces.iter().enumerate() {
                if !reached[b] && meet(&faces[a], face) {
                    reached[b] = true;
                    todo.push(b);
                }
            }
        }
        if reached.contains(&false) {
            return Err(KernelError::failed(
                "the faces of a curve on faces must meet at edges: pick faces that join one \
                 another, each sharing an edge with another of them",
            ));
        }
        if let Some(bounds) = shape.bounds
            && points
                .iter()
                .any(|p| (0..3).any(|k| p[k] < bounds.min[k] - 1e-6 || p[k] > bounds.max[k] + 1e-6))
        {
            return Err(KernelError::failed(
                "the curve leaves the face between its points: it would cross a hole or the \
                 face's boundary; move or add points so that it stays on the face",
            ));
        }
        Ok(mock_polyline_spline(points))
    }

    // Faces narrower than a tolerance (mitcad#4822): faces whose role is
    // `sliver` are narrower than any tolerance; they and their edges go, the
    // rest of the body stays as it was (taking out a band of no width keeps
    // the volume).
    fn clean_sliver_faces(
        &self,
        body: &MockShape,
        tolerance: f64,
    ) -> Result<Option<mitcad_model_base::kernel::SliverCleaned<MockShape>>, KernelError> {
        self.offered(
            "clean_sliver_faces",
            "faces narrower than a tolerance taken out",
        )?;
        if tolerance <= 0.0 || tolerance.is_nan() {
            return Err(KernelError::failed(
                "the tolerance must be greater than zero",
            ));
        }
        let narrow = |face: &FaceName| face.role == "sliver";
        let faces = body.faces.iter().filter(|f| narrow(f)).count();
        if faces == 0 {
            return Ok(None);
        }
        // (Counted only where it changes something: every fallback asks.)
        self.call("clean_sliver_faces")?;
        let mut cleaned = body.clone();
        cleaned.faces.retain(|f| !narrow(f));
        cleaned.edges.retain(|(a, b)| !narrow(a) && !narrow(b));
        Ok(Some(mitcad_model_base::kernel::SliverCleaned {
            body: cleaned,
            faces,
            details: format!("{faces} faces with the role sliver"),
        }))
    }

    // Wrap Body (mitcad#5024): the spec recorded (`wrap_body origin <p>
    // along <d> away <d> radius <mm>`, ` full turn` after it for a body
    // that goes once round, mitcad#5420), the body with its faces as they
    // were (their names kept), its history `wrapped(<body>)` and its box
    // that of its box's corners mapped.
    fn wrap_body(
        &self,
        body: &MockShape,
        spec: &mitcad_model_base::kernel::WrapBodySpec,
    ) -> Result<MockShape, KernelError> {
        self.offered("wrap_body", "wrapping bodies round an axis")?;
        self.call("wrap_body")?;
        let rounded = |v: [f64; 3]| v.map(|x| number(round(x))).join(", ");
        self.specs.borrow_mut().push(format!(
            "wrap_body origin [{}] along [{}] away [{}] radius {}{}",
            rounded(spec.origin),
            rounded(spec.along),
            rounded(spec.away),
            number(round(spec.radius)),
            if spec.full_turn { " full turn" } else { "" }
        ));
        let across = mitcad_vec3::cross(spec.along, spec.away);
        let centre = mitcad_vec3::sub(spec.origin, mitcad_vec3::scale(spec.away, spec.radius));
        let map = |p: [f64; 3]| {
            let d = mitcad_vec3::sub(p, spec.origin);
            let (s, t, h) = (
                mitcad_vec3::dot(d, across),
                mitcad_vec3::dot(d, spec.along),
                mitcad_vec3::dot(d, spec.away),
            );
            let (phi, r) = (s / spec.radius, spec.radius + h);
            let mut q = mitcad_vec3::add(centre, mitcad_vec3::scale(spec.along, t));
            q = mitcad_vec3::add(q, mitcad_vec3::scale(spec.away, r * phi.cos()));
            mitcad_vec3::add(q, mitcad_vec3::scale(across, r * phi.sin()))
        };
        let bounds = body.bounds.map(|b| {
            let corners: Vec<[f64; 3]> = b.corners().map(map).collect();
            BoundingBox {
                min: std::array::from_fn(|i| {
                    corners.iter().map(|c| c[i]).fold(f64::INFINITY, f64::min)
                }),
                max: std::array::from_fn(|i| {
                    corners
                        .iter()
                        .map(|c| c[i])
                        .fold(f64::NEG_INFINITY, f64::max)
                }),
            }
        });
        Ok(MockShape {
            history: format!("wrapped({})", body.history),
            bounds,
            ..body.clone()
        })
    }

    /// Records `split_faces_along_curves(<faces> by <chains>, extend <e>)`
    /// and splits each named face in two (`#0`, `#1`), as `split_faces`
    /// does (mitcad#5358). Chains with an end outside the body's box (by
    /// more than 0.01 mm) are refused as the OCCT kernel refuses a curve
    /// off the surface.
    fn split_faces_along_curves(
        &self,
        _feature: FeatureUid,
        body: &MockShape,
        faces: &[FaceName],
        chains: &[Vec<PathCurve>],
        extend: bool,
    ) -> Result<MockShape, KernelError> {
        self.offered(
            "split_faces_along_curves",
            "splitting faces along curves on them",
        )?;
        self.call("split_faces_along_curves")?;
        let named: Vec<String> = faces.iter().map(ToString::to_string).collect();
        self.specs.borrow_mut().push(format!(
            "split_faces_along_curves({} by {}, extend {extend})",
            named.join(", "),
            describe_chains(chains)
        ));
        mock_curves_on(body, chains)?;
        let mut shape = MockShape {
            history: format!("split_faces({})", body.history),
            ..body.clone()
        };
        for face in faces_matching(body, faces) {
            shape.faces.retain(|f| *f != face);
            shape.faces.push(face.clone().piece(0));
            shape.faces.push(face.piece(1));
        }
        Ok(shape)
    }

    // Sketch curves the kernel cannot build (mitcad#4817): a B-spline the
    // OCCT kernel refuses (its data inconsistent, a degree over 25, knots
    // that decrease, an end knot more than `degree + 1` times or an inner
    // one more than `degree` times, knots within 1e-12 one, as the OCCT
    // facade groups them) is refused with a reason; every other curve is
    // built.
    fn curve_refusal(
        &self,
        curve: &mitcad_model_base::kernel::Curve3,
    ) -> Result<Option<String>, KernelError> {
        self.offered("curve_refusal", "checking that a curve can be built")?;
        let mitcad_model_base::kernel::Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } = curve
        else {
            return Ok(None);
        };
        let p = *degree as usize;
        if !(1..=25).contains(&p)
            || poles.len() < 2
            || knots.len() != poles.len() + p + 1
            || !(weights.is_empty() || weights.len() == poles.len())
        {
            return Ok(Some("a B-spline has inconsistent data".to_owned()));
        }
        if knots.windows(2).any(|w| w[1] < w[0]) {
            return Ok(Some("a B-spline's knots decrease".to_owned()));
        }
        let mut runs: Vec<(f64, usize)> = Vec::new();
        for k in knots {
            match runs.last_mut() {
                Some((value, run)) if (k - *value).abs() <= 1e-12 * value.abs().max(1.0) => {
                    *run += 1
                }
                _ => runs.push((*k, 1)),
            }
        }
        let last = runs.len() - 1;
        let refused = runs.len() < 2
            || runs.iter().enumerate().any(|(i, (_, run))| {
                if i == 0 || i == last {
                    *run > p + 1
                } else {
                    *run > p
                }
            });
        Ok(refused.then(|| "a B-spline's knot multiplicities are not valid".to_owned()))
    }

    // Sketch section reads that go on past a cancel (mitcad#4163).

    /// With `continued_section_hold`: the body's section as
    /// `section_curves` makes it (counted there), handed back by a call of
    /// `mitcad_model_base::abandon::continued` that waits for the hold, deaf
    /// to any cancel, as one face's intersection with the plane in OCCT.
    /// Without it: Unsupported.
    fn continued_section_curves(
        &self,
        shape: &MockShape,
        plane: &mitcad_model_base::datum::DatumPlane,
        key: mitcad_model_base::abandon::ContinuedKey,
    ) -> Result<Vec<mitcad_model_base::kernel::SectionCurve>, KernelError> {
        self.offered(
            "continued_section_curves",
            "sections that go on past a cancel",
        )?;
        let Some(hold) = self.continued_section_hold.borrow().clone() else {
            return Err(KernelError::Unsupported(
                "sections that go on past a cancel",
            ));
        };
        *self
            .calls
            .borrow_mut()
            .entry("continued_section_curves")
            .or_default() += 1;
        let monitor = self.interrupt.borrow().clone();
        mitcad_model_base::abandon::continued(
            MockCalls,
            &self.continued_sections,
            key,
            monitor,
            || {
                let made = self.section_curves(shape, None, plane);
                let call: mitcad_model_base::abandon::ContinuedCall<
                    Vec<mitcad_model_base::kernel::SectionCurve>,
                > = Box::new(move || {
                    hold.wait_open();
                    made
                });
                Ok(call)
            },
        )
    }

    // Face sets (mitcad#5629).

    /// With `box_faces` and `box_edges`, a box's faces: each edge between
    /// two of its sides square to each other (opposite sides do not meet)
    /// the line on its bounds (`edge_geometry`), from the
    /// corner at the bounds' least along it to the one at their most (the
    /// corners numbered by which of x, y and z they are high on), on the
    /// outer wires; any other face is unsupported.
    fn face_set_edges(
        &self,
        shape: &MockShape,
        faces: &[FaceName],
    ) -> Result<mitcad_model_base::kernel::FaceSetEdges, KernelError> {
        self.offered("face_set_edges", "the boundary of a set of faces")?;
        use mitcad_model_base::kernel::{FaceSetEdge, FaceSetEdges};
        let unsupported = KernelError::Unsupported("the boundary of faces other than a box's");
        let (true, true, Some(bounds)) = (self.box_faces.get(), self.box_edges.get(), shape.bounds)
        else {
            return Err(unsupported);
        };
        let mut set = Vec::new();
        for name in faces {
            let found: Vec<usize> = (0..shape.faces.len())
                .filter(|&i| shape.faces[i].matches(name))
                .collect();
            if found.is_empty() {
                return Err(KernelError::failed(format!("the body has no face {name}")));
            }
            for i in found {
                if !set.contains(&i) {
                    set.push(i);
                }
            }
        }
        let index = |face: &FaceName| shape.faces.iter().position(|f| f == face);
        let mut edges = Vec::new();
        for (a, b) in &shape.edges {
            let sides = [index(a), index(b)];
            if !sides.iter().any(|s| s.is_some_and(|i| set.contains(&i))) {
                continue;
            }
            let (Some((axis_a, high_a)), Some((axis_b, high_b))) =
                (box_side(plain_role(a)), box_side(plain_role(b)))
            else {
                return Err(unsupported);
            };
            // Opposite sides, which the mock box lists as a pair too, do
            // not meet.
            if axis_a == axis_b {
                continue;
            }
            let along = 3 - axis_a - axis_b;
            let corner = |high: bool| {
                [(axis_a, high_a), (axis_b, high_b), (along, high)]
                    .iter()
                    .filter(|(_, h)| *h)
                    .map(|(axis, _)| 1 << axis)
                    .sum::<usize>()
            };
            edges.push(FaceSetEdge {
                faces: sides,
                vertices: [Some(corner(false)), Some(corner(true))],
                length: bounds.max[along] - bounds.min[along],
                outer_wire: true,
            });
        }
        Ok(FaceSetEdges { faces: set, edges })
    }

    // Chamfers that keep the strips they leave (mitcad#5849): counted, the
    // narrowest strip kept in the record, then the mock's chamfer (it
    // leaves no strips).
    fn chamfer_keeping_strips(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        sets: &[Chamfer<'_>],
        corner: ChamferCorner,
        setbacks: &[mitcad_model_base::kernel::CornerSetback],
        kept_strip: f64,
    ) -> Result<MockShape, KernelError> {
        self.offered(
            "chamfer_keeping_strips",
            "chamfers that keep the strips they leave",
        )?;
        self.call("chamfer_keeping_strips")?;
        self.kept_strips.borrow_mut().push(kept_strip);
        if setbacks.is_empty() {
            self.chamfer(feature, body, sets, corner)
        } else {
            self.chamfer_with_setbacks(feature, body, sets, corner, setbacks)
        }
    }

    // An importer's fillet (mitcad#5974): counted, then the mock's fillet
    // (its results close cleanly).
    fn fillet_as_imported(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        sets: &[FilletSet<'_>],
        rolling_ball_corners: bool,
        setbacks: &[mitcad_model_base::kernel::CornerSetback],
    ) -> Result<MockShape, KernelError> {
        self.offered("fillet_as_imported", "an importer's fillet")?;
        self.call("fillet_as_imported")?;
        if setbacks.is_empty() {
            self.fillet(feature, body, sets, rolling_ball_corners)
        } else {
            self.fillet_with_setbacks(feature, body, sets, rolling_ball_corners, setbacks)
        }
    }

    /// By the bodies' boxes, with `measures_selections` as
    /// `measure_between`; counted (mitcad#6061).
    fn touch_within(
        &self,
        a: &MockShape,
        b: &MockShape,
        distance: f64,
    ) -> Result<bool, KernelError> {
        self.offered("touch_within", "measurement")?;
        if !self.measures_selections.get() {
            return Err(KernelError::Unsupported("measurement"));
        }
        self.call("touch_within")?;
        let (box_a, _) = self.selection_box(a, None)?;
        let (box_b, _) = self.selection_box(b, None)?;
        let (on_a, on_b) = closest_in_boxes(&box_a, &box_b);
        Ok(mitcad_vec3::distance(on_a, on_b) <= distance)
    }

    // A loft's connection lines (mitcad#4669): counted; one straight line
    // from each section to the next, at the sections' indices along X (a
    // point section at its point), so that tests see one line per span.
    fn loft_connections(
        &self,
        _tool: &MockShape,
        spec: &LoftSpec<'_, MockShape>,
    ) -> Result<Vec<Vec<[f64; 3]>>, KernelError> {
        self.offered("loft_connections", "loft connection lines")?;
        self.call("loft_connections")?;
        let at = |i: usize| match spec.sections[i] {
            LoftSection::Point(p) => p,
            _ => [i as f64, 0.0, 0.0],
        };
        Ok((1..spec.sections.len())
            .map(|i| vec![at(i - 1), at(i)])
            .collect())
    }

    // A copied design's results under its copy's names (mitcad#6081).

    /// The shape with its faces renamed; its history names the copies too,
    /// as the operations on the copies would have written it.
    fn copied_shape(
        &self,
        shape: &MockShape,
        features: &std::collections::BTreeMap<FeatureUid, FeatureUid>,
        renamed: &dyn Fn(&str) -> Option<String>,
    ) -> Result<MockShape, KernelError> {
        self.offered("copied_shape", "shapes under a copy's names")?;
        self.call("copied_shape")?;
        let face = |face: &FaceName| -> Result<FaceName, KernelError> {
            renamed(&face.to_string())
                .and_then(|name| name.parse().ok())
                .ok_or_else(|| KernelError::failed("a name of the body has no copy"))
        };
        let mut history = String::with_capacity(shape.history.len());
        let mut rest = shape.history.as_str();
        while let Some(at) = rest.find('F') {
            let digits = rest[at + 1..]
                .bytes()
                .take_while(u8::is_ascii_digit)
                .count();
            let end = at + 1 + digits;
            let copied = rest[at..end]
                .parse::<FeatureUid>()
                .ok()
                .and_then(|uid| features.get(&uid));
            history.push_str(&rest[..at]);
            match copied {
                Some(uid) => history.push_str(&uid.to_string()),
                None => history.push_str(&rest[at..end]),
            }
            rest = &rest[end..];
        }
        history.push_str(rest);
        Ok(MockShape {
            history,
            faces: shape.faces.iter().map(face).collect::<Result<_, _>>()?,
            edges: shape
                .edges
                .iter()
                .map(|(a, b)| Ok((face(a)?, face(b)?)))
                .collect::<Result<_, KernelError>>()?,
            bounds: shape.bounds,
            parts: shape
                .parts
                .iter()
                .map(|part| self.copied_shape(part, features, renamed))
                .collect::<Result<_, _>>()?,
            prisms: Vec::new(),
        })
    }

    // Surface types of faces (mitcad#5960): each face's kind as `faces`
    // gives it (`surfaces`, planes otherwise); a face of `spline_faces` a
    // spline on that surface when it is one of the five analytic ones.
    fn face_surface_types(
        &self,
        shape: &MockShape,
    ) -> Result<Vec<mitcad_model_base::kernel::FaceSurfaceType>, KernelError> {
        self.offered("face_surface_types", "surface types of faces")?;
        self.call("face_surface_types")?;
        let surfaces = self.surfaces.borrow();
        let splines = self.spline_faces.borrow();
        Ok(shape
            .faces
            .iter()
            .map(|face| {
                let name = face.to_string();
                let kind = surfaces
                    .get(&name)
                    .map_or("plane", SurfaceGeometry::kind)
                    .to_owned();
                if splines.contains(&name) {
                    let analytic = matches!(
                        kind.as_str(),
                        "plane" | "cylinder" | "cone" | "sphere" | "torus"
                    )
                    .then_some(kind);
                    mitcad_model_base::kernel::FaceSurfaceType {
                        surface: "spline".to_owned(),
                        analytic,
                    }
                } else {
                    mitcad_model_base::kernel::FaceSurfaceType {
                        surface: kind,
                        analytic: None,
                    }
                }
            })
            .collect())
    }

    // Flatten (mitcad#6260): the spec recorded (`flatten <faces> faces, cut
    // [<edges>], seam <point or none>, <in place or on xy>`), a sheet of
    // one face `<feature>:flat(<face>)` for each of the faces, an edge
    // between each two whose edge the body has and that is not cut, each of
    // those a fold of a right angle towards the net's side. A face of
    // `face_bendings` is refused as curved two ways.
    fn flatten_faces(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        spec: &mitcad_model_base::kernel::FlattenSpec<'_>,
    ) -> Result<mitcad_model_base::kernel::Flattened<MockShape>, KernelError> {
        self.offered("flatten_faces", "laying faces flat as one net")?;
        self.call("flatten_faces")?;
        let picked: Vec<FaceName> = body
            .faces
            .iter()
            .filter(|f| spec.faces.is_empty() || spec.faces.iter().any(|r| f.matches(r)))
            .cloned()
            .collect();
        let cut: Vec<String> = spec.cut_edges.iter().map(ToString::to_string).collect();
        let seam = spec.seam.map_or_else(
            || "none".to_owned(),
            |p| format!("[{}]", p.map(|x| number(round(x))).join(", ")),
        );
        self.specs.borrow_mut().push(format!(
            "flatten {} faces, cut [{}], seam {seam}, {}",
            picked.len(),
            cut.join(", "),
            if spec.on_xy { "on xy" } else { "in place" }
        ));
        if picked
            .iter()
            .any(|f| self.face_bendings.borrow().contains_key(&f.to_string()))
        {
            return Err(KernelError::failed(KernelError::FLATTEN_TWO_WAYS));
        }
        let flat = |face: &FaceName| {
            FaceName::new(
                feature,
                "flat",
                Some(mitcad_model_base::topo::RoleKey::Face(Box::new(
                    face.clone(),
                ))),
            )
        };
        let edges: Vec<(FaceName, FaceName)> = body
            .edges
            .iter()
            .filter(|(a, b)| a != b && picked.contains(a) && picked.contains(b))
            .filter(|(a, b)| {
                let edge = EdgeName::new(a.clone(), b.clone());
                !spec.cut_edges.iter().any(|c| c.faces() == edge.faces())
            })
            .map(|(a, b)| (flat(a), flat(b)))
            .collect();
        let folds = edges
            .iter()
            .map(|(a, b)| mitcad_model_base::kernel::FlattenFold {
                edge: EdgeName::new(a.clone(), b.clone()),
                angle: std::f64::consts::FRAC_PI_2,
            })
            .collect();
        Ok(mitcad_model_base::kernel::Flattened {
            shape: MockShape {
                history: format!("flatten({},sheet)", body.history),
                faces: picked.iter().map(flat).collect(),
                edges,
                bounds: body.bounds,
                parts: Vec::new(),
                prisms: Vec::new(),
            },
            folds,
        })
    }

    // Rebuild Surface (mitcad#6976): the body with its history marked
    // rebuilt; each of the faces from 77 x 6 control points to 8 x 6, or to
    // the chosen degree and spans', half the tolerance off. A face of
    // `face_bendings` is no B-spline and stays; with a tolerance under a
    // micrometre no face can be rebuilt.
    fn rebuild_surface(
        &self,
        body: &MockShape,
        faces: &[FaceName],
        spec: &mitcad_model_base::kernel::RebuildSpec,
    ) -> Result<mitcad_model_base::kernel::RebuiltSurface<MockShape>, KernelError> {
        use mitcad_model_base::kernel::{FaceRebuild, RebuildOutcome};
        self.offered("rebuild_surface", "rebuilt surfaces")?;
        self.call("rebuild_surface")?;
        for face in faces {
            if !body.has_face(face) {
                return Err(KernelError::failed(format!("the body has no face {face}")));
            }
        }
        let basis = spec.chosen.map_or_else(
            || "automatic".to_owned(),
            |c| format!("degree {}, {} x {} spans", c.degree, c.u, c.v),
        );
        self.specs.borrow_mut().push(format!(
            "rebuild_surface({} faces, {}, {basis}, {})",
            faces.len(),
            number(spec.tolerance),
            spec.continuity.as_str()
        ));
        if spec.tolerance < 1e-3 {
            return Err(KernelError::failed(
                KernelError::REBUILD_SURFACE_NONE_WITHIN,
            ));
        }
        let rows = body
            .faces
            .iter()
            .filter(|f| faces.is_empty() || faces.iter().any(|r| f.matches(r)))
            .map(|face| {
                let spline = !self.face_bendings.borrow().contains_key(&face.to_string());
                let after = spec
                    .chosen
                    .map_or([8, 6], |c| [c.degree + c.u, c.degree + c.v]);
                FaceRebuild {
                    face: face.to_string(),
                    outcome: if spline {
                        RebuildOutcome::Rebuilt
                    } else {
                        RebuildOutcome::OtherSurface
                    },
                    before: if spline { [77, 6] } else { [0, 0] },
                    after: if spline { after } else { [0, 0] },
                    deviation: if spline { spec.tolerance / 2.0 } else { 0.0 },
                    at: [0.0; 3],
                }
            })
            .collect();
        let mut rebuilt = body.clone();
        rebuilt.history = format!("rebuilt({})", body.history);
        Ok(mitcad_model_base::kernel::RebuiltSurface {
            shape: rebuilt,
            faces: rows,
        })
    }

    // An open edge measured (mitcad#6374): of the opening's
    // `free_edge_curves`, lines and conics, the one whose middle is nearest
    // the one point, as a shape without faces, `open_edge(<n>)`, bounded by
    // the curve; its edge `(<curve>, <curve>)` has the curve's geometry
    // (`free_edge_copies`).
    fn free_edge_copy(
        &self,
        shape: &MockShape,
        opening: &mitcad_model_base::surface_modelling::OpeningEdges<'_>,
        curve: &FaceName,
    ) -> Result<MockShape, KernelError> {
        self.offered("free_edge_copy", "copies of open edges")?;
        self.call("free_edge_copy")?;
        let [point] = opening.at else {
            return Err(KernelError::failed(
                "copy of an open edge: one point picks one edge",
            ));
        };
        let all = self.opening_curves(
            shape,
            &mitcad_model_base::surface_modelling::OpeningEdges {
                index: opening.index,
                faces: opening.faces,
                at: &[],
            },
        )?;
        let nearest = all
            .iter()
            .filter_map(|edge| mock_open_edge(&edge.curve))
            .min_by(|a, b| {
                mitcad_vec3::distance(a.middle, *point)
                    .total_cmp(&mitcad_vec3::distance(b.middle, *point))
            })
            .ok_or_else(|| KernelError::failed("no edges selected"))?;
        let mut copies = self.free_edge_copies.borrow_mut();
        let history = format!("open_edge({})", copies.len());
        copies.insert(history.clone(), nearest.geometry);
        Ok(MockShape {
            history,
            faces: Vec::new(),
            edges: vec![(curve.clone(), curve.clone())],
            bounds: points_box(&nearest.points),
            parts: Vec::new(),
            prisms: Vec::new(),
        })
    }

    // What the design import asks of a kernel ([`replay`], mitcad#6630).

    /// By [`MockKernel::invalid`].
    fn is_valid(&self, shape: &MockShape) -> Result<bool, KernelError> {
        match self.invalid {
            Some(marker) => Ok(!shape.history.contains(marker)),
            None => Err(KernelError::Unsupported("validity checks")),
        }
    }

    /// With [`MockKernel::lists_new_faces`].
    fn new_faces(
        &self,
        before: &[&MockShape],
        after: &MockShape,
        _count: usize,
    ) -> Result<Vec<mitcad_model_base::kernel::NewFace>, KernelError> {
        if !self.lists_new_faces {
            return Err(KernelError::Unsupported("new faces"));
        }
        Ok(Self::replay_new_faces(before, after))
    }

    /// With [`MockKernel::change_slack`].
    fn changed_volume(
        &self,
        before: &[&MockShape],
        after: &[&MockShape],
    ) -> Result<(f64, f64), KernelError> {
        let slack = self
            .change_slack
            .ok_or(KernelError::Unsupported("changed volume"))?;
        Ok((self.replay_change(before, after), slack))
    }

    /// With [`MockKernel::replays`] (mitcad#4429): as `replace_faces`, a
    /// history of its own.
    fn replace_faces_carrying_tangent(
        &self,
        feature: FeatureUid,
        body: &MockShape,
        faces: &[FaceName],
        _target: &ToolInput<'_, MockShape>,
    ) -> Result<MockShape, KernelError> {
        if !self.replays {
            return Err(KernelError::Unsupported(
                "replace face carrying its tangent faces",
            ));
        }
        Ok(Self::replay_replaced(
            "replace_carried",
            feature,
            body,
            faces,
            false,
        ))
    }

    // Curves taken to their nearest points on faces (mitcad#6977).

    /// Records `nearest_curves <n> curve(s) from <x,y,z> onto <parts>` in
    /// `specs` (the parts as [`Kernel::shape_section`] records them); the
    /// pieces of `crossing` when set, else the source as it is.
    fn nearest_curves(
        &self,
        source: &[PathCurve],
        onto: &[mitcad_model_base::kernel::SectionPart<'_, MockShape>],
    ) -> Result<Vec<mitcad_model_base::kernel::Curve3>, KernelError> {
        self.offered("nearest_curves", "curves projected normal to faces")?;
        self.call("nearest_curves")?;
        let from = source
            .first()
            .and_then(|p| mitcad_model_base::curves::curve_ends(&p.curve))
            .map_or_else(
                || "a closed curve".to_owned(),
                |([x, y, z], _)| format!("{},{},{}", x + 0.0, y + 0.0, z + 0.0),
            );
        let parts: Vec<String> = onto
            .iter()
            .map(|part| {
                let faces: Vec<String> = part.faces.iter().map(ToString::to_string).collect();
                if faces.is_empty() {
                    part.shape.history.clone()
                } else {
                    format!("{}[{}]", part.shape.history, faces.join(","))
                }
            })
            .collect();
        self.specs.borrow_mut().push(format!(
            "nearest_curves {} curve(s) from {from} onto {}",
            source.len(),
            parts.join(" + ")
        ));
        Ok(self
            .crossing
            .borrow()
            .clone()
            .unwrap_or_else(|| source.iter().map(|p| p.curve.clone()).collect()))
    }

    // Silhouettes and isoclines as model curves (mitcad#7003).

    /// The `silhouettes` of the faces asked for (of every face of the shape
    /// that has some, by name, when none is), whatever the direction and the
    /// angle, which are recorded in `specs` as `isoclines <faces> along
    /// <direction> at <angle in degrees>`.
    fn isoclines(
        &self,
        shape: &MockShape,
        faces: &[FaceName],
        direction: [f64; 3],
        angle: f64,
    ) -> Result<Vec<mitcad_model_base::kernel::Curve3>, KernelError> {
        self.offered("isoclines", "silhouette curves")?;
        self.call("isoclines")?;
        let names: Vec<String> = faces.iter().map(ToString::to_string).collect();
        self.specs.borrow_mut().push(format!(
            "isoclines {} along {} at {}",
            if names.is_empty() {
                "all".to_owned()
            } else {
                names.join(",")
            },
            direction.map(|v| number(round(v))).join(","),
            number(round(angle.to_degrees()))
        ));
        let known = self.silhouettes.borrow();
        if names.is_empty() {
            return Ok(known
                .iter()
                .filter(|(name, _)| {
                    name.parse::<FaceName>()
                        .is_ok_and(|face| shape.has_face(&face))
                })
                .flat_map(|(_, curves)| curves.iter().cloned())
                .collect());
        }
        Ok(names
            .iter()
            .filter_map(|name| known.get(name))
            .flatten()
            .cloned()
            .collect())
    }

    // Faces offset alone with the roundings beside them kept (mitcad#7919):
    // the shape gets the moved face's place, a flat end's through the bounds
    // along z and a round face's through its cylinder, so that a feature
    // that reads the size back finds the one it asked for.
    fn offset_faces_keeping_rounds(
        &self,
        _feature: FeatureUid,
        body: &MockShape,
        faces: &[FaceName],
        distance: f64,
    ) -> Result<MockShape, KernelError> {
        self.offered(
            "offset_faces_keeping_rounds",
            "offset faces keeping the roundings beside them",
        )?;
        self.call("offset_faces_keeping_rounds")?;
        let mut moved = MockShape {
            history: format!("offset({},{},rounds)", body.history, number(distance)),
            ..body.clone()
        };
        for face in faces {
            if let Ok(cylinder) = self.cylinder_of(body, face) {
                let out = if cylinder.internal {
                    -distance
                } else {
                    distance
                };
                self.shape_cylinders.borrow_mut().insert(
                    (moved.history.clone(), face.to_string()),
                    Cylinder {
                        radius: cylinder.radius + out,
                        ..cylinder
                    },
                );
            } else if let Some(bounds) = &mut moved.bounds {
                match plain_role(face) {
                    "end" | "end_b" => bounds.max[2] += distance,
                    "start" | "end_a" => bounds.min[2] -= distance,
                    _ => {}
                }
            }
        }
        Ok(moved)
    }
}

/// What a continued call's own thread needs of the mock kernel (mitcad#4163,
/// `MockKernel::continued_section_curves`): nothing; its calls do not look
/// at a monitor.
#[derive(Clone, Copy)]
struct MockCalls;

impl mitcad_model_base::abandon::KernelCalls for MockCalls {
    type Progress = ();

    fn current(&self) -> Option<(Arc<RecomputeMonitor>, Option<()>)> {
        None
    }

    fn start_thread(&self) {}

    fn interruptible(
        &self,
        _monitor: &Arc<RecomputeMonitor>,
        _progress: Option<()>,
        call: &mut dyn FnMut(),
    ) {
        call();
    }

    fn stack_size(&self) -> usize {
        1 << 20
    }
}

/// The mock's corners of dressed edges (mitcad#3952): each three faces of
/// the body that meet pairwise in edges of `edges`, set back `distance`.
fn mock_corners(
    body: &MockShape,
    edges: &[EdgeName],
    distance: f64,
) -> Vec<mitcad_model_base::kernel::CornerSetback> {
    let dressed: Vec<&(FaceName, FaceName)> =
        edges.iter().flat_map(|e| body.matching_edges(e)).collect();
    let meet = |x: &FaceName, y: &FaceName| {
        dressed
            .iter()
            .any(|(a, b)| (a == x && b == y) || (a == y && b == x))
    };
    let faces = &body.faces;
    let mut corners = Vec::new();
    for i in 0..faces.len() {
        for j in i + 1..faces.len() {
            for k in j + 1..faces.len() {
                let (a, b, c) = (&faces[i], &faces[j], &faces[k]);
                if meet(a, b)
                    && meet(b, c)
                    && meet(a, c)
                    && let Some(vertex) =
                        mitcad_model_base::topo::VertexName::new([a.clone(), b.clone(), c.clone()])
                {
                    corners.push(mitcad_model_base::kernel::CornerSetback { vertex, distance });
                }
            }
        }
    }
    corners
}

/// A mock dressup's history with its listed setbacks (mitcad#3952), each
/// at one of `corners`, its distance above zero. As the geometry, the mock
/// refuses a listed setback, placed at its vertex (mitcad#4000), that is
/// shorter than the roundings' or bevels' reach there (its corner's
/// worked-out setback over `factor`: the largest radius or distance),
/// longer than the corner's edges (the mock's edges are all as long as the
/// body's smallest extent), or that leaves none of an edge between two
/// listed corners at its ends (two corners that share two faces).
fn with_setbacks(
    history: &str,
    body: &MockShape,
    corners: &[mitcad_model_base::kernel::CornerSetback],
    factor: f64,
    setbacks: &[mitcad_model_base::kernel::CornerSetback],
) -> Result<String, KernelError> {
    use mitcad_model_base::notice::{FeatureError, NoticePlace};
    let refused = |message: &str, detail: String, at: &[&mitcad_model_base::topo::VertexName]| {
        KernelError::failed(
            FeatureError::new(message)
                .with_places(at.iter().map(|v| NoticePlace::vertex(v.to_string())))
                .with_detail(detail)
                .text(),
        )
    };
    let edge = body.bounds.as_ref().map_or(f64::INFINITY, |b| {
        (0..3)
            .map(|axis| b.max[axis] - b.min[axis])
            .fold(f64::INFINITY, f64::min)
    });
    let mut listed = Vec::with_capacity(setbacks.len());
    for setback in setbacks {
        let at = [&setback.vertex];
        if !(setback.distance.is_finite() && setback.distance > 0.0) {
            return Err(refused(
                "a corner's setback must be a distance greater than zero",
                format!(
                    "the setback at vertex {} must be a distance greater than zero",
                    setback.vertex
                ),
                &at,
            ));
        }
        let Some(corner) = corners.iter().find(|c| c.vertex == setback.vertex) else {
            return Err(refused(
                "no corner is set back at a listed vertex",
                format!("no corner is set back at vertex {}", setback.vertex),
                &at,
            ));
        };
        if setback.distance < corner.distance / factor {
            return Err(refused(
                "the setback at a corner is too small: the roundings meet each other farther \
                 from the vertex",
                format!("the setback at vertex {} is too small", setback.vertex),
                &at,
            ));
        }
        if setback.distance >= edge {
            return Err(refused(
                "an edge at a corner is shorter than the setback",
                format!(
                    "a setback corner at vertex {}, where an edge is shorter than the setback",
                    setback.vertex
                ),
                &at,
            ));
        }
        listed.push(format!("{}={}", setback.vertex, number(setback.distance)));
    }
    for (i, a) in setbacks.iter().enumerate() {
        for b in &setbacks[..i] {
            let shared = a
                .vertex
                .faces()
                .iter()
                .filter(|f| b.vertex.faces().contains(f))
                .count();
            if shared >= 2 && a.distance + b.distance >= edge {
                return Err(refused(
                    "the setbacks at the two ends of an edge leave none of it between them",
                    format!(
                        "the setbacks at vertices {} and {} leave none of their edge between them",
                        b.vertex, a.vertex
                    ),
                    &[&b.vertex, &a.vertex],
                ));
            }
        }
    }
    let inner = history.strip_suffix(')').unwrap_or(history);
    Ok(format!("{inner},setbacks {})", listed.join(";")))
}

/// A polyline through points as a B-spline of degree 1 (the mock's curve
/// on a face, mitcad#3532): the points its poles, its knots 0, 0, 1, ...,
/// n - 2, n - 1, n - 1.
fn mock_polyline_spline(points: &[[f64; 3]]) -> mitcad_model_base::kernel::Curve3 {
    let n = points.len();
    let mut knots = vec![0.0];
    knots.extend((0..n).map(|i| i as f64));
    knots.push((n - 1) as f64);
    mitcad_model_base::kernel::Curve3::BSpline {
        degree: 1,
        poles: points.to_vec(),
        weights: Vec::new(),
        knots,
    }
}

/// The role of a mock imported free curve without a name of its own
/// (mitcad#3475).
const MOCK_IMPORTED_CURVE: &str = "import_curve";

/// How many free curves the copies of edges in a mock shape's history made
/// (mitcad#3360): the counts `curves(<count>,…)` holds.
fn mock_free_curve_count(history: &str) -> usize {
    history
        .match_indices("curves(")
        .filter_map(|(at, tag)| {
            let rest = &history[at + tag.len()..];
            rest[..rest.find(',')?].parse::<usize>().ok()
        })
        .sum()
}

/// The indices of a mock shape's free curves (mitcad#3475): its edges
/// `(<c>, <c>)` whose `<c>` is none of its faces.
fn mock_free_curves(shape: &MockShape) -> Vec<usize> {
    shape
        .edges
        .iter()
        .enumerate()
        .filter(|(_, (a, b))| a == b && !shape.faces.contains(a))
        .map(|(i, _)| i)
        .collect()
}

/// A side of a mock shape's box: its four corners and its outward normal.
type MockSide = ([[f64; 3]; 4], [f64; 3]);

/// The sides of a shape's bounding box its faces stand for (face `i` on
/// side `i` modulo 6, the sides in turn -Z, +Z, -Y, +Y, -X, +X, six for a
/// shape without faces), of the faces named or of all (mitcad#2517).
fn mock_face_sides(shape: &MockShape, faces: &[FaceName]) -> Result<Vec<MockSide>, KernelError> {
    let Some(bounds) = shape.bounds else {
        return Ok(Vec::new());
    };
    let corner = |i: u32| -> [f64; 3] {
        std::array::from_fn(|axis| {
            if (i >> axis) & 1 == 1 {
                bounds.max[axis]
            } else {
                bounds.min[axis]
            }
        })
    };
    let sides: [([u32; 4], [f64; 3]); 6] = [
        ([0, 2, 3, 1], [0.0, 0.0, -1.0]),
        ([4, 5, 7, 6], [0.0, 0.0, 1.0]),
        ([0, 1, 5, 4], [0.0, -1.0, 0.0]),
        ([2, 6, 7, 3], [0.0, 1.0, 0.0]),
        ([0, 4, 6, 2], [-1.0, 0.0, 0.0]),
        ([1, 3, 7, 5], [1.0, 0.0, 0.0]),
    ];
    let count = if shape.faces.is_empty() {
        6
    } else {
        shape.faces.len()
    };
    let mut indices: Vec<usize> = Vec::new();
    if faces.is_empty() {
        indices.extend(0..count);
    } else {
        for name in faces {
            let found: Vec<usize> = shape
                .faces
                .iter()
                .enumerate()
                .filter(|(_, f)| f.matches(name))
                .map(|(i, _)| i)
                .collect();
            if found.is_empty() {
                return Err(KernelError::failed(format!("the body has no face {name}")));
            }
            for i in found {
                if !indices.contains(&i) {
                    indices.push(i);
                }
            }
        }
    }
    Ok(indices
        .into_iter()
        .map(|i| {
            let (quad, normal) = sides[i % 6];
            (quad.map(corner), normal)
        })
        .collect())
}

/// A mock path curve's point at `fraction` of its parameter range: lines
/// and conics; None for other curves (mitcad#1405).
fn mock_curve_point(curve: &mitcad_model_base::kernel::Curve3, fraction: f64) -> Option<[f64; 3]> {
    use mitcad_model_base::kernel::Curve3;
    match curve {
        Curve3::Line { start, end } => Some(std::array::from_fn(|i| {
            start[i] + fraction * (end[i] - start[i])
        })),
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            ..
        } => Some(mitcad_model_base::curves::conic_point(
            *center,
            *normal,
            *x_axis,
            (*major, *minor),
            start + fraction * (end - start),
        )),
        _ => None,
    }
}

/// Where the line through `a` along `along` meets the surface the curves
/// make swept along the unit vector `sweep` (lines and circular arcs; other
/// curves are not met): the meeting nearest to `a`, or None (mitcad#1405).
fn mock_crossing(
    a: [f64; 3],
    along: [f64; 3],
    curves: &[PathCurve],
    sweep: [f64; 3],
) -> Option<[f64; 3]> {
    use mitcad_model_base::kernel::Curve3;
    use mitcad_vec3::{add, cross, dot, norm, scale, sub};
    // A vector without its part along the sweep.
    let flat = |v: [f64; 3]| sub(v, scale(sweep, dot(v, sweep)));
    let mut best: Option<(f64, [f64; 3])> = None;
    let mut take = |t: f64| {
        if best.is_none_or(|(b, _)| t.abs() < b.abs()) {
            best = Some((t, add(a, scale(along, t))));
        }
    };
    for piece in curves {
        match &piece.curve {
            Curve3::Line { start, end } => {
                let w = flat(sub(*end, *start));
                let m = cross(sub(*end, *start), sweep);
                let across = dot(along, m);
                if across.abs() <= 1e-12 || dot(w, w) <= 1e-24 {
                    continue;
                }
                let t = -dot(sub(a, *start), m) / across;
                let p = add(a, scale(along, t));
                let u = dot(flat(sub(p, *start)), w) / dot(w, w);
                if (-1e-9..=1.0 + 1e-9).contains(&u) {
                    take(t);
                }
            }
            Curve3::Conic {
                center,
                normal,
                x_axis,
                major,
                minor,
                start,
                end,
                closed,
            } if (major - minor).abs() <= 1e-9 * major.abs().max(1.0) => {
                let base = flat(sub(a, *center));
                let d = flat(along);
                let (qa, qb, qc) = (
                    dot(d, d),
                    2.0 * dot(base, d),
                    dot(base, base) - major * major,
                );
                let disc = qb * qb - 4.0 * qa * qc;
                if qa <= 1e-24 || disc < 0.0 {
                    continue;
                }
                let y_axis = cross(*normal, *x_axis);
                for sign in [-1.0, 1.0] {
                    let t = (-qb + sign * disc.sqrt()) / (2.0 * qa);
                    let v = add(base, scale(d, t));
                    if norm(v) <= 1e-12 {
                        continue;
                    }
                    let angle = dot(v, y_axis).atan2(dot(v, *x_axis));
                    let (low, high) = if start <= end {
                        (*start, *end)
                    } else {
                        (*end, *start)
                    };
                    let turn = std::f64::consts::TAU;
                    let within = *closed
                        || (-2..=2).any(|k| {
                            let shifted = angle + f64::from(k) * turn;
                            (low - 1e-9..=high + 1e-9).contains(&shifted)
                        });
                    if within {
                        take(t);
                    }
                }
            }
            _ => {}
        }
    }
    best.map(|(_, p)| p)
}

/// The part and place `part(<kind>;<x>,<y>,<z>)` in a mock shape's history
/// gives (repeated parts, mitcad#1277).
/// A shape as a part of the size of its bounds and its number of faces,
/// at its bounds' lowest corner (`copies_by_size`, mitcad#2691).
fn sized_part(shape: &MockShape) -> Option<(String, [f64; 3])> {
    let b = shape.bounds?;
    let kind = format!(
        "{}x{}x{}/{}",
        number(b.max[0] - b.min[0]),
        number(b.max[1] - b.min[1]),
        number(b.max[2] - b.min[2]),
        shape.faces.len()
    );
    Some((kind, b.min))
}

fn mock_part(history: &str) -> Option<(String, [f64; 3])> {
    let start = history.find("part(")? + "part(".len();
    let rest = &history[start..];
    let (kind, rest) = rest.split_once(';')?;
    let (place, _) = rest.split_once(')')?;
    let mut at = [0.0; 3];
    let mut values = place.split(',');
    for value in &mut at {
        *value = values.next()?.trim().parse().ok()?;
    }
    Some((kind.to_owned(), at))
}

/// A chain of a body's edges as `3 edges, 1 openings` (the named edges
/// must be the body's).
fn describe_body_edges(
    edges: &mitcad_model_base::surface_modelling::BodyEdges<'_, MockShape>,
) -> Result<String, KernelError> {
    for edge in edges.edges {
        if edges.body.matching_edges(edge).is_empty() {
            return Err(KernelError::failed(format!("the body has no edge {edge}")));
        }
    }
    Ok(format!(
        "{} edges, {} openings",
        edges.edges.len(),
        edges.openings.len()
    ))
}

/// A surface body of one face `<feature>:<role>`.
fn one_face_sheet(feature: FeatureUid, role: &str) -> MockShape {
    MockShape {
        history: format!("{role}({feature},sheet)"),
        faces: vec![FaceName::new(feature, role, None)],
        edges: Vec::new(),
        bounds: None,
        parts: Vec::new(),
        prisms: Vec::new(),
    }
}

/// [`MockKernel::open_faces`] of a shape and its parts.
fn open_mock(shape: &MockShape, feature: FeatureUid, roles: &[&str]) -> MockShape {
    let dropped = |face: &FaceName| face.feature == feature && roles.contains(&face.role.as_str());
    MockShape {
        history: format!("open({},sheet)", shape.history),
        faces: shape
            .faces
            .iter()
            .filter(|f| !dropped(f))
            .cloned()
            .collect(),
        edges: shape
            .edges
            .iter()
            .filter(|(a, b)| !dropped(a) && !dropped(b))
            .cloned()
            .collect(),
        bounds: shape.bounds,
        parts: shape
            .parts
            .iter()
            .map(|p| open_mock(p, feature, roles))
            .collect(),
        prisms: Vec::new(),
    }
}

/// Chains as `c1>c2 | c3` (mitcad#455).
/// Refuses chains with an end outside the body's box by more than 0.01 mm,
/// in the words the OCCT kernel uses for a curve off the surface
/// (mitcad#5358); a body without a box takes any.
fn mock_curves_on(body: &MockShape, chains: &[Vec<PathCurve>]) -> Result<(), KernelError> {
    let Some(bounds) = body.bounds else {
        return Ok(());
    };
    let off = chains
        .iter()
        .flatten()
        .filter_map(|p| mitcad_model_base::curves::curve_ends(&p.curve))
        .flat_map(|(start, end)| [start, end])
        .any(|p| (0..3).any(|k| p[k] < bounds.min[k] - 0.01 || p[k] > bounds.max[k] + 0.01));
    if off {
        return Err(KernelError::failed(
            "the curve does not lie on the surface: pick a curve drawn on it",
        ));
    }
    Ok(())
}

/// What a sweep or a loft was given ([`MockKernel::given_outlines`]): the
/// outer outline of each region, the ends of the open curves of each chain.
pub type GivenOutlines = Vec<Vec<[f64; 3]>>;

/// A region's outer outline where `frame` places it.
fn outline_in_space(
    frame: &mitcad_model_base::profile::SketchFrame,
    region: &mitcad_model_base::profile::ProfileRegion,
) -> Vec<[f64; 3]> {
    region.polygons().first().map_or_else(Vec::new, |outline| {
        outline.iter().map(|p| frame.point(*p)).collect()
    })
}

/// The ends of a chain's open curves.
fn ends_in_space(curves: &[PathCurve]) -> Vec<[f64; 3]> {
    curves
        .iter()
        .filter_map(|piece| mitcad_model_base::curves::curve_ends(&piece.curve))
        .flat_map(|(a, b)| [a, b])
        .collect()
}

fn describe_chains(chains: &[Vec<PathCurve>]) -> String {
    chains
        .iter()
        .map(|chain| {
            chain
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(">")
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// A sheet of one face `<feature>:side(<curve>)` per curve of the chains,
/// neighbours in a chain meeting in an edge.
fn sheet_of_chains(history: String, feature: FeatureUid, chains: &[Vec<PathCurve>]) -> MockShape {
    let side = |name: &str| {
        FaceName::side(
            feature,
            SegmentKey::closed(
                mitcad_model_base::ids::EntityUid::parse_curve(name)
                    .unwrap_or(mitcad_model_base::ids::EntityUid(0)),
            ),
        )
    };
    let mut faces = Vec::new();
    let mut edges = Vec::new();
    for chain in chains {
        for (i, piece) in chain.iter().enumerate() {
            faces.push(side(&piece.name));
            if i > 0 {
                edges.push((side(&chain[i - 1].name), side(&piece.name)));
            }
        }
    }
    MockShape {
        history,
        faces,
        edges,
        bounds: None,
        parts: Vec::new(),
        prisms: Vec::new(),
    }
}

/// A mock gear body: a face per curve and the given ones.
fn mock_gear(
    feature: FeatureUid,
    loops: &[Vec<mitcad_model_base::segments::NamedSegment>],
    caps: &[&str],
    points: Vec<[f64; 3]>,
) -> Result<MockShape, KernelError> {
    let mut faces: Vec<FaceName> = caps
        .iter()
        .map(|c| FaceName::new(feature, c, None))
        .collect();
    for segment in loops.iter().flatten() {
        let name: FaceName = format!("{feature}:{}", segment.name)
            .parse()
            .map_err(|_| KernelError::failed(format!("bad face name {}", segment.name)))?;
        if !faces.contains(&name) {
            faces.push(name);
        }
    }
    let bounds = (!points.is_empty()).then(|| BoundingBox {
        min: std::array::from_fn(|i| points.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min)),
        max: std::array::from_fn(|i| {
            points
                .iter()
                .map(|p| p[i])
                .fold(f64::NEG_INFINITY, f64::max)
        }),
    });
    Ok(MockShape {
        history: format!("gear({feature})"),
        faces,
        edges: Vec::new(),
        bounds,
        parts: Vec::new(),
        prisms: Vec::new(),
    })
}

/// A mock shape with its faces renamed ([`MockKernel::rename_faces`]).
fn renamed(
    shape: &MockShape,
    wrap: &Option<(FeatureUid, String)>,
    renames: &[(FaceName, FaceName)],
) -> MockShape {
    let rename = |face: &FaceName| -> FaceName {
        if let Some((_, to)) = renames.iter().find(|(from, _)| from == face) {
            return to.clone();
        }
        match wrap {
            Some((feature, role)) => {
                FaceName::new(*feature, role, Some(RoleKey::Face(Box::new(face.clone()))))
            }
            None => face.clone(),
        }
    };
    let mut faces: Vec<FaceName> = Vec::new();
    for face in &shape.faces {
        let new = rename(face);
        if !faces.contains(&new) {
            faces.push(new);
        }
    }
    MockShape {
        history: shape.history.clone(),
        faces,
        edges: shape
            .edges
            .iter()
            .map(|(a, b)| (rename(a), rename(b)))
            .collect(),
        bounds: shape.bounds,
        parts: shape
            .parts
            .iter()
            .map(|p| renamed(p, wrap, renames))
            .collect(),
        prisms: Vec::new(),
    }
}

/// A glyph of "Mock Strokes" (mitcad#3465): letters drawn as overlapping
/// strokes, each stroke a contour, as some fonts draw them (em units, 0.7
/// em high). `T` a bar and a stem whose top lies on the bar's (clockwise,
/// as TrueType draws outer contours), `t` two crossing strokes, `e` a
/// ring with a curved top and a bar across its counter, `R` a stem, a
/// bowl with a curved side and a counter on the stem's side, and a leg
/// into the bowl, `A` two legs and a crossbar closing a counter no contour
/// draws, `B` a stem and two overlapping bowls with their counters, `i` a
/// stem and a dot apart. None for other characters (the box letters).
fn stroke_glyph(c: char) -> Option<Vec<Vec<Vec<[f64; 2]>>>> {
    let polygon = |points: &[[f64; 2]]| -> Vec<Vec<[f64; 2]>> {
        (0..points.len())
            .map(|i| vec![points[i], points[(i + 1) % points.len()]])
            .collect()
    };
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64, ccw: bool| {
        let mut corners = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        if !ccw {
            corners.reverse();
        }
        polygon(&corners)
    };
    Some(match c {
        'T' => vec![
            rect(0.05, 0.6, 0.6, 0.7, false),
            rect(0.275, 0.0, 0.375, 0.7, false),
        ],
        't' => vec![
            rect(0.25, 0.0, 0.35, 0.7, false),
            rect(0.1, 0.4, 0.5, 0.5, false),
        ],
        'e' => vec![
            vec![
                vec![[0.1, 0.0], [0.6, 0.0]],
                vec![[0.6, 0.0], [0.6, 0.5]],
                vec![[0.6, 0.5], [0.35, 0.9], [0.1, 0.5]],
                vec![[0.1, 0.5], [0.1, 0.0]],
            ],
            rect(0.2, 0.1, 0.5, 0.55, false),
            rect(0.15, 0.25, 0.55, 0.35, true),
        ],
        'R' => vec![
            rect(0.1, 0.0, 0.25, 0.7, true),
            vec![
                vec![[0.1, 0.35], [0.45, 0.35]],
                vec![[0.45, 0.35], [0.65, 0.525], [0.45, 0.7]],
                vec![[0.45, 0.7], [0.1, 0.7]],
                vec![[0.1, 0.7], [0.1, 0.35]],
            ],
            rect(0.25, 0.45, 0.42, 0.6, false),
            polygon(&[[0.45, 0.0], [0.6, 0.0], [0.42, 0.4], [0.3, 0.4]]),
        ],
        'A' => vec![
            polygon(&[[0.05, 0.0], [0.17, 0.0], [0.4, 0.7], [0.28, 0.7]]),
            polygon(&[[0.53, 0.0], [0.65, 0.0], [0.42, 0.7], [0.3, 0.7]]),
            rect(0.2, 0.2, 0.5, 0.3, true),
        ],
        'B' => vec![
            rect(0.1, 0.0, 0.25, 0.7, true),
            rect(0.1, 0.35, 0.55, 0.7, true),
            rect(0.3, 0.45, 0.45, 0.6, false),
            rect(0.1, 0.0, 0.6, 0.38, true),
            rect(0.3, 0.1, 0.5, 0.28, false),
        ],
        'i' => vec![
            rect(0.25, 0.0, 0.35, 0.5, true),
            rect(0.25, 0.6, 0.35, 0.7, true),
        ],
        _ => return None,
    })
}

/// The role a mock face's geometry follows: a derived part's face named
/// after its source's (`F7:part(F2:end(…))`) is that face's; the end faces
/// of derived parts are an extrusion's start and end.
/// An edge's curve as a piece of a path of edges
/// ([`MockKernel::edge_paths`], mitcad#3981): a line from `start` along
/// `x`, or an arc about `center` counter-clockwise from `x` towards `y`,
/// `sweep` radians; run backwards when `reversed`.
struct MockPiece {
    start: [f64; 3],
    x: [f64; 3],
    y: [f64; 3],
    center: Option<[f64; 3]>,
    radius: f64,
    sweep: f64,
    length: f64,
    reversed: bool,
}

impl MockPiece {
    fn of(curve: &CurveGeometry) -> Option<Self> {
        use mitcad_vec3::{cross, dot, norm, sub, unit};
        match curve {
            CurveGeometry::Line { start, end } => {
                let length = norm(sub(*end, *start));
                Some(Self {
                    start: *start,
                    x: unit(sub(*end, *start))?,
                    y: [0.0; 3],
                    center: None,
                    radius: 0.0,
                    sweep: 0.0,
                    length,
                    reversed: false,
                })
            }
            CurveGeometry::Circle {
                center,
                normal,
                radius,
                start,
                end,
            } => {
                let n = unit(*normal)?;
                let x = unit(sub(*start, *center))?;
                let y = cross(n, x);
                let to = sub(*end, *center);
                let mut sweep = dot(to, y)
                    .atan2(dot(to, x))
                    .rem_euclid(std::f64::consts::TAU);
                if sweep <= 1e-12 {
                    sweep = std::f64::consts::TAU;
                }
                Some(Self {
                    start: *start,
                    x,
                    y,
                    center: Some(*center),
                    radius: *radius,
                    sweep,
                    length: radius * sweep,
                    reversed: false,
                })
            }
            CurveGeometry::Other { .. } => None,
        }
    }

    /// The point and unit tangent at arc length `s` along its own
    /// direction; beyond the ends straight on.
    fn own(&self, s: f64) -> ([f64; 3], [f64; 3]) {
        use mitcad_vec3::{add, scale};
        let Some(center) = self.center else {
            return (add(self.start, scale(self.x, s)), self.x);
        };
        let a = (s / self.radius).clamp(0.0, self.sweep);
        let point = add(
            center,
            add(
                scale(self.x, self.radius * a.cos()),
                scale(self.y, self.radius * a.sin()),
            ),
        );
        let tangent = add(scale(self.x, -a.sin()), scale(self.y, a.cos()));
        let beyond = if s < 0.0 {
            s
        } else if s > self.length {
            s - self.length
        } else {
            0.0
        };
        (add(point, scale(tangent, beyond)), tangent)
    }

    /// As [`Self::own`], along the way the path runs.
    fn at(&self, s: f64) -> ([f64; 3], [f64; 3]) {
        if self.reversed {
            let (p, t) = self.own(self.length - s);
            (p, mitcad_vec3::scale(t, -1.0))
        } else {
            self.own(s)
        }
    }

    /// Its start and end, the way the path runs.
    fn ends(&self) -> ([f64; 3], [f64; 3]) {
        (self.at(0.0).0, self.at(self.length).0)
    }

    /// The arc length of its point nearest to `p`.
    fn nearest(&self, p: [f64; 3]) -> f64 {
        let at = |s: f64| mitcad_vec3::distance(self.at(s).0, p);
        let steps = 256;
        let step = self.length / f64::from(steps);
        let i = (0..=steps)
            .min_by(|a, b| at(f64::from(*a) * step).total_cmp(&at(f64::from(*b) * step)))
            .unwrap_or(0);
        let (mut a, mut b) = (
            (f64::from(i) - 1.0).max(0.0) * step,
            (f64::from(i) + 1.0).min(f64::from(steps)) * step,
        );
        let ratio = (5.0_f64.sqrt() - 1.0) / 2.0;
        for _ in 0..80 {
            let c = b - ratio * (b - a);
            let d = a + ratio * (b - a);
            if at(c) < at(d) {
                b = d;
            } else {
                a = c;
            }
        }
        (a + b) / 2.0
    }
}

impl MockKernel {
    /// The side of the bounds (0 to 5: -Z, +Z, -Y, +Y, -X, +X) the triangles
    /// of a shape's face `index` lie on: with `box_faces` a box's face where
    /// [`Kernel::face_plane`] has it (mitcad#6902), any other the sides in
    /// turn.
    fn meshed_side(&self, shape: &MockShape, index: usize) -> usize {
        shape
            .faces
            .get(index)
            .filter(|_| self.box_faces.get())
            .and_then(|face| box_side(plain_role(face)))
            .map_or(index % 6, |(axis, high)| 2 * (2 - axis) + usize::from(high))
    }

    /// The side of the bounds a face lies on: a box's, or an extruded
    /// rectangle's ([`MockKernel::extruded_boxes`], mitcad#7286).
    fn side_of(&self, face: &FaceName) -> Option<(usize, bool)> {
        let role = plain_role(face);
        if let Some(side) = box_side(role) {
            return Some(side);
        }
        if !self.extruded_boxes.get() {
            return None;
        }
        match role {
            "start" | "end_a" => Some((2, false)),
            "end" | "end_b" => Some((2, true)),
            _ => {
                let normal = *self
                    .extruded_sides
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get(&plain_face(face).to_string())?;
                let axis = (0..3).find(|i| normal[*i].abs() > 1.0 - 1e-9)?;
                Some((axis, normal[axis] > 0.0))
            }
        }
    }

    /// The extrusion a shape is made of, measured exactly
    /// ([`MockKernel::prism_profiles`], mitcad#6562).
    fn prism_of(&self, shape: &MockShape) -> Option<MockPrism> {
        if !self.prism_profiles.get() {
            return None;
        }
        let feature = shape.faces.first()?.feature;
        self.prisms
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&feature)
            .cloned()
    }
}

/// A box primitive's face (mitcad#524, `MockKernel::box_faces`): the axis
/// it lies across and whether on the bounds' high side.
fn box_side(role: &str) -> Option<(usize, bool)> {
    match role {
        "bottom" => Some((2, false)),
        "top" => Some((2, true)),
        "side0" => Some((1, false)),
        "side1" => Some((0, true)),
        "side2" => Some((1, true)),
        "side3" => Some((0, false)),
        _ => None,
    }
}

/// The point of a cylinder nearest to `near` with the outward normal there
/// ([`MockKernel::cylinder_points`], mitcad#5531): endless along its axis;
/// with `half`, only the half on that side (a point beyond it goes to the
/// nearer of the two lines that bound the half).
fn mock_cylinder_point(
    origin: [f64; 3],
    axis: [f64; 3],
    radius: f64,
    half: Option<[f64; 3]>,
    near: [f64; 3],
) -> Result<mitcad_model_base::datum::SurfacePoint, KernelError> {
    use mitcad_vec3::{add_scaled, cross, dot, sub, unit};
    let axis = unit(axis).ok_or(KernelError::failed("the cylinder has no axis"))?;
    let offset = sub(near, origin);
    let along = dot(offset, axis);
    let foot = add_scaled(origin, axis, along);
    let mut out = unit(add_scaled(offset, axis, -along))
        .ok_or(KernelError::failed("the point is on the cylinder's axis"))?;
    if let Some(side) = half.and_then(unit)
        && dot(out, side) < 0.0
    {
        let edge = cross(axis, side);
        out = if dot(out, edge) >= 0.0 {
            edge
        } else {
            edge.map(|v| -v)
        };
    }
    Ok(mitcad_model_base::datum::SurfacePoint {
        point: add_scaled(foot, out, radius),
        normal: out,
    })
}

/// The rectangle of `bounds` on a box's side across `axis`, on the high or
/// the low side ([`MockKernel::box_face_outlines`], mitcad#3337): its four
/// edges as lines, end to end.
fn box_side_outline(
    bounds: &BoundingBox,
    axis: usize,
    high: bool,
) -> Vec<mitcad_model_base::kernel::Curve3> {
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let corner = |u: f64, v: f64| {
        let mut p = [0.0; 3];
        p[axis] = if high {
            bounds.max[axis]
        } else {
            bounds.min[axis]
        };
        p[a] = u;
        p[b] = v;
        p
    };
    let corners = [
        corner(bounds.min[a], bounds.min[b]),
        corner(bounds.max[a], bounds.min[b]),
        corner(bounds.max[a], bounds.max[b]),
        corner(bounds.min[a], bounds.max[b]),
    ];
    (0..4)
        .map(|i| mitcad_model_base::kernel::Curve3::Line {
            start: corners[i],
            end: corners[(i + 1) % 4],
        })
        .collect()
}

/// Where a segment from `from` to `to` crosses the round walls of the tube
/// `MockKernel::tube_bore` makes of bounds (mitcad#1262): the fraction of
/// the way and whether it enters the material there, in order along it,
/// between the bounds' bottom and top.
fn tube_crossings(b: &BoundingBox, bore: f64, from: [f64; 3], to: [f64; 3]) -> Vec<(f64, bool)> {
    let centre = [(b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0];
    let outer = (b.max[0] - b.min[0]) / 2.0;
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let p = [from[0] - centre[0], from[1] - centre[1]];
    // |p + t d|^2 = r^2 in the plane across the axis.
    let a = d[0] * d[0] + d[1] * d[1];
    if a < 1e-24 {
        return Vec::new();
    }
    let half_b = p[0] * d[0] + p[1] * d[1];
    let c0 = p[0] * p[0] + p[1] * p[1];
    let mut out = Vec::new();
    for (radius, outside) in [(bore, false), (outer, true)] {
        let disc = half_b * half_b - a * (c0 - radius * radius);
        if radius <= 0.0 || disc <= 0.0 {
            continue;
        }
        for t in [(-half_b - disc.sqrt()) / a, (-half_b + disc.sqrt()) / a] {
            let z = from[2] + t * d[2];
            if t <= 0.0 || t >= 1.0 || z < b.min[2] || z > b.max[2] {
                continue;
            }
            // Moving out (the squared radius growing) enters at the bore
            // and leaves at the outside.
            let growing = half_b + t * a > 0.0;
            out.push((t, growing != outside));
        }
    }
    out.sort_by(|x, y| x.0.total_cmp(&y.0));
    out
}

/// Where a segment from `from` to `to` passes through a box `b`: the
/// fractions of the way where it enters and leaves it, None when it misses
/// it.
fn box_span(b: &BoundingBox, from: [f64; 3], to: [f64; 3]) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
    for i in 0..3 {
        let d = to[i] - from[i];
        if d.abs() < 1e-12 {
            if from[i] < b.min[i] || from[i] > b.max[i] {
                return None;
            }
            continue;
        }
        let (a, c) = ((b.min[i] - from[i]) / d, (b.max[i] - from[i]) / d);
        t0 = t0.max(a.min(c));
        t1 = t1.min(a.max(c));
    }
    (t0 < t1).then_some((t0, t1))
}

/// Where a segment crosses the material of the square tube
/// `MockKernel::square_tube_walls` makes of bounds (mitcad#4373): a box
/// longer along z than across is a tube along z with walls `wall` thick
/// (the cavity runs its whole length), any other a solid box. The fraction
/// of the way and whether it enters the material there, in order along it,
/// between 0 and 1.
fn square_tube_crossings(
    b: &BoundingBox,
    wall: f64,
    from: [f64; 3],
    to: [f64; 3],
    inner_reversed: bool,
) -> Vec<(f64, bool)> {
    let mut events = Vec::new();
    let Some((t0, t1)) = box_span(b, from, to) else {
        return events;
    };
    events.push((t0, true));
    events.push((t1, false));
    let width = [b.max[0] - b.min[0], b.max[1] - b.min[1]];
    let length = b.max[2] - b.min[2];
    let tube = length > width[0].max(width[1]) && width.iter().all(|w| *w > 2.0 * wall);
    if tube {
        let cavity = BoundingBox {
            min: [b.min[0] + wall, b.min[1] + wall, b.min[2]],
            max: [b.max[0] - wall, b.max[1] - wall, b.max[2]],
        };
        if let Some((s0, s1)) = box_span(&cavity, from, to) {
            // Into the cavity the segment leaves the material, out of it it
            // enters again.
            events.push((s0, inner_reversed));
            events.push((s1, !inner_reversed));
        }
    }
    events.retain(|(t, _)| *t > 0.0 && *t < 1.0);
    events.sort_by(|x, y| x.0.total_cmp(&y.0));
    events
}

fn plain_role(face: &FaceName) -> &str {
    match (face.role.as_str(), &face.key) {
        ("part", Some(RoleKey::Face(inner))) => plain_role(inner),
        (role, _) => role,
    }
}

/// The source's face of a derived part's face (`F7:part(F3:side(…))`).
fn plain_face(face: &FaceName) -> &FaceName {
    match (face.role.as_str(), &face.key) {
        ("part", Some(RoleKey::Face(inner))) => plain_face(inner),
        _ => face,
    }
}

/// A box moved by `t`: the box of its moved corners.
fn moved_bounds(b: &BoundingBox, t: &Transform) -> BoundingBox {
    let corners: Vec<[f64; 3]> = b.corners().map(|c| t.apply_point(c)).collect();
    BoundingBox {
        min: std::array::from_fn(|i| corners.iter().map(|c| c[i]).fold(f64::INFINITY, f64::min)),
        max: std::array::from_fn(|i| {
            corners
                .iter()
                .map(|c| c[i])
                .fold(f64::NEG_INFINITY, f64::max)
        }),
    }
}

/// The closest points of two boxes (mitcad#646): on each axis where they
/// overlap, the middle of the overlap on both.
fn closest_in_boxes(a: &BoundingBox, b: &BoundingBox) -> ([f64; 3], [f64; 3]) {
    let mut on_a = [0.0; 3];
    let mut on_b = [0.0; 3];
    for i in 0..3 {
        if a.max[i] < b.min[i] {
            (on_a[i], on_b[i]) = (a.max[i], b.min[i]);
        } else if b.max[i] < a.min[i] {
            (on_a[i], on_b[i]) = (a.min[i], b.max[i]);
        } else {
            let middle = (a.min[i].max(b.min[i]) + a.max[i].min(b.max[i])) / 2.0;
            (on_a[i], on_b[i]) = (middle, middle);
        }
    }
    (on_a, on_b)
}

/// The box of mock B-rep data, `<min x>,<min y>,<min z>,<max x>,…`.
fn read_mock_box(text: &str) -> Option<BoundingBox> {
    let values = text
        .split(',')
        .map(|value| value.parse::<f64>().ok())
        .collect::<Option<Vec<f64>>>()?;
    (values.len() == 6).then(|| BoundingBox {
        min: std::array::from_fn(|i| values[i]),
        max: std::array::from_fn(|i| values[i + 3]),
    })
}

/// The shape of mock B-rep data ("<faces> <history>", the faces with
/// `@<box>` behind them when it holds one), face i named
/// `<feature>:import(<first_face + i>)`, and its number of faces.
fn read_mock_brep(
    feature: FeatureUid,
    data: &[u8],
    first_face: u32,
) -> Result<(MockShape, u32), KernelError> {
    let text = std::str::from_utf8(data).map_err(|_| KernelError::failed("not mock data"))?;
    let (count, history) = text
        .split_once(' ')
        .ok_or_else(|| KernelError::failed("not mock data"))?;
    let (count, bounds) = match count.split_once('@') {
        Some((count, place)) => (
            count,
            read_mock_box(place).ok_or_else(|| KernelError::failed("not mock data"))?,
        ),
        None => (
            count,
            BoundingBox {
                min: [0.0; 3],
                max: [10.0; 3],
            },
        ),
    };
    let count: u32 = count
        .parse()
        .map_err(|_| KernelError::failed("not mock data"))?;
    let face = |i: u32| FaceName::new(feature, "import", Some(RoleKey::Index(first_face + i)));
    // The free curves the data holds come back without names of their own
    // (mitcad#3475), each `<F>:import_curve(<k>)` as the pair of itself.
    let curve = |k: u32| FaceName::new(feature, MOCK_IMPORTED_CURVE, Some(RoleKey::Index(k)));
    let curves = mock_free_curve_count(history) as u32;
    let shape = MockShape {
        history: format!(
            "import({feature}:{first_face}..{},{history})",
            first_face + count
        ),
        faces: (0..count).map(face).collect(),
        edges: (0..count)
            .map(|i| (face(i), face((i + 1) % count)))
            .chain((0..curves).map(|k| (curve(k), curve(k))))
            .collect(),
        bounds: Some(bounds),
        parts: Vec::new(),
        prisms: Vec::new(),
    };
    Ok((shape, count))
}

/// A free edge's curve as `free_edge_copy` takes it (mitcad#6374).
struct MockOpenEdge {
    middle: [f64; 3],
    geometry: CurveGeometry,
    /// Points its box holds: a line's ends, a circle's four quarters.
    points: Vec<[f64; 3]>,
}

/// A line or a circle or arc of free edges; None for other curves.
fn mock_open_edge(curve: &mitcad_model_base::kernel::Curve3) -> Option<MockOpenEdge> {
    use mitcad_model_base::kernel::Curve3;
    match curve {
        Curve3::Line { start, end } => Some(MockOpenEdge {
            middle: std::array::from_fn(|i| (start[i] + end[i]) / 2.0),
            geometry: CurveGeometry::Line {
                start: *start,
                end: *end,
            },
            points: vec![*start, *end],
        }),
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } if major == minor => {
            let y_axis = mitcad_vec3::cross(*normal, *x_axis);
            let at = |t: f64| -> [f64; 3] {
                std::array::from_fn(|i| {
                    center[i] + major * (t.cos() * x_axis[i] + t.sin() * y_axis[i])
                })
            };
            let points = if *closed {
                (0..4)
                    .map(|k| at(*start + f64::from(k) * std::f64::consts::FRAC_PI_2))
                    .collect()
            } else {
                vec![at(*start), at((start + end) / 2.0), at(*end)]
            };
            Some(MockOpenEdge {
                middle: at((start + end) / 2.0),
                geometry: CurveGeometry::Circle {
                    center: *center,
                    normal: *normal,
                    radius: *major,
                    start: at(*start),
                    end: if *closed { at(*start) } else { at(*end) },
                },
                points,
            })
        }
        _ => None,
    }
}

/// The box of points (None without points).
fn points_box(points: &[[f64; 3]]) -> Option<BoundingBox> {
    let first = *points.first()?;
    let mut b = BoundingBox {
        min: first,
        max: first,
    };
    for p in points {
        for (k, c) in p.iter().enumerate() {
            b.min[k] = b.min[k].min(*c);
            b.max[k] = b.max[k].max(*c);
        }
    }
    Some(b)
}

/// A mock shape as the mock kernel stores it.
#[derive(serde::Serialize, serde::Deserialize)]
struct StoredMock {
    history: String,
    faces: Vec<FaceName>,
    edges: Vec<(FaceName, FaceName)>,
    bounds: Option<([f64; 3], [f64; 3])>,
    parts: Vec<StoredMock>,
}

impl StoredMock {
    fn new(shape: &MockShape) -> Self {
        Self {
            history: shape.history.clone(),
            faces: shape.faces.clone(),
            edges: shape.edges.clone(),
            bounds: shape.bounds.map(|b| (b.min, b.max)),
            parts: shape.parts.iter().map(Self::new).collect(),
        }
    }

    fn shape(self) -> MockShape {
        MockShape {
            history: self.history,
            faces: self.faces,
            edges: self.edges,
            bounds: self.bounds.map(|(min, max)| BoundingBox { min, max }),
            parts: self.parts.into_iter().map(Self::shape).collect(),
            prisms: Vec::new(),
        }
    }
}

/// A copy of a mock shape moved by `transform`, faces renamed by `instance`.
fn transformed(shape: &MockShape, transform: &Transform, instance: Option<Instance>) -> MockShape {
    let rename = |face: &FaceName| match instance {
        Some(instance) => instance.face(face.clone()),
        None => face.clone(),
    };
    let bounds = shape.bounds.map(|b| {
        let corners: Vec<[f64; 3]> = b.corners().map(|c| transform.apply_point(c)).collect();
        BoundingBox {
            min: std::array::from_fn(|i| {
                corners.iter().map(|c| c[i]).fold(f64::INFINITY, f64::min)
            }),
            max: std::array::from_fn(|i| {
                corners
                    .iter()
                    .map(|c| c[i])
                    .fold(f64::NEG_INFINITY, f64::max)
            }),
        }
    });
    let t = transform.translation;
    let tag = match instance {
        Some(instance) => format!(",inst{}", instance.index),
        None => String::new(),
    };
    MockShape {
        history: format!(
            "moved({},{},{},{}{tag})",
            shape.history,
            number(round(t[0])),
            number(round(t[1])),
            number(round(t[2]))
        ),
        faces: shape.faces.iter().map(rename).collect(),
        edges: shape
            .edges
            .iter()
            .map(|(a, b)| (rename(a), rename(b)))
            .collect(),
        bounds,
        parts: shape
            .parts
            .iter()
            .map(|p| transformed(p, transform, instance))
            .collect(),
        prisms: prisms::moved(&shape.prisms, transform),
    }
}

/// Rounded to 1e-9 so that histories compare.
fn round(value: f64) -> f64 {
    let rounded = (value * 1e9).round() / 1e9;
    if rounded == 0.0 { 0.0 } else { rounded }
}

/// One line about an extrusion's spec, for tests to look at.
fn describe_extrude(spec: &ExtrudeFeatureSpec<'_, MockShape>) -> String {
    let start = match &spec.start {
        ExtrudeStart::Offset(offset) => format!("offset {}", number(*offset)),
        ExtrudeStart::Object(bound) => format!("object {}", describe_target(&bound.target)),
    };
    let side = |side: &ExtrudeSide<MockShape>| {
        let end = match &side.end {
            SideEnd::Distance(d) => format!("distance {}", number(*d)),
            SideEnd::Target(bound) => format!(
                "to {} offset {}",
                describe_target(&bound.target),
                number(bound.offset)
            ),
            SideEnd::Mirrored => "mirrored".to_owned(),
        };
        let thin = side
            .thin
            .map(|w| match w.location {
                WallLocation::Both => format!(
                    " thin Both {} {}",
                    number(w.thickness),
                    number(w.thickness2)
                ),
                _ => format!(" thin {:?} {}", w.location, number(w.thickness)),
            })
            .unwrap_or_default();
        // Taper Edges (mitcad#3910): the walls leaned one by one.
        let walls = side
            .walls
            .as_ref()
            .map(|walls| format!(" walls [{}]", describe_walls(walls)))
            .unwrap_or_default();
        format!("{end} taper {}{thin}{walls}", number(side.taper))
    };
    let mut text = format!(
        "extrude {} along {:?} from {start}: {}",
        spec.feature,
        spec.direction,
        side(&spec.side1)
    );
    if let Some(two) = &spec.side2 {
        text.push_str(&format!("; {}", side(two)));
    }
    if spec.direction_by_offset {
        text.push_str(" directed by its offset");
    }
    text
}

/// Walls leaned one by one (Taper Edges, mitcad#3910): `<face> <taper>`
/// each, joined by `, `, the angles rounded as other mock texts are.
fn describe_walls(walls: &[mitcad_model_base::kernel::WallTaper]) -> String {
    walls
        .iter()
        .map(|w| format!("{} {}", w.face, number(round(w.taper))))
        .collect::<Vec<_>>()
        .join(", ")
}

fn describe_target(target: &Target<MockShape>) -> String {
    match target {
        Target::Plane(plane) => format!("plane {:?} {:?}", plane.origin, plane.normal),
        Target::Face { face, extend, .. } => format!("face {face} extend {extend}"),
        Target::Body { body, through } => format!("body {} through {through}", body.history),
    }
}

/// A point's distance from a revolve's axis and where along the axis it
/// lies (mitcad#1632).
fn revolve_radius(axis: &Axis, p: [f64; 3]) -> (f64, f64) {
    let d = axis.direction;
    let rel: [f64; 3] = std::array::from_fn(|i| p[i] - axis.origin[i]);
    let t = rel[0] * d[0] + rel[1] * d[1] + rel[2] * d[2];
    let off: [f64; 3] = std::array::from_fn(|i| rel[i] - t * d[i]);
    (
        (off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt(),
        t,
    )
}

/// The class of the mock's face `face` on the box `b` about the plane
/// through `origin` with unit normal `n` ([`MockKernel::symmetry_faces`]):
/// on the side of `b` that [`Kernel::triangle_mesh_faces`] puts it on
/// (side `i` of -Z, +Z, -Y, +Y, -X, +X for face `i` modulo 6), sampled on a
/// grid of 21 x 21 points, each mirrored in the plane and measured from
/// the nearest surface of `boxes`: symmetric when every sample is within
/// `tolerance`, unique when none is, asymmetric otherwise.
fn mock_face_symmetry(
    b: &BoundingBox,
    face: usize,
    boxes: &[BoundingBox],
    origin: [f64; 3],
    n: [f64; 3],
    tolerance: f64,
) -> mitcad_model_base::kernel::SymmetryClass {
    use mitcad_model_base::kernel::SymmetryClass;
    // The distance of a point from a box's surface.
    let from_surface = |b: &BoundingBox, q: [f64; 3]| -> f64 {
        let outside: f64 = (0..3)
            .map(|k| (b.min[k] - q[k]).max(q[k] - b.max[k]).max(0.0).powi(2))
            .sum::<f64>()
            .sqrt();
        if outside > 0.0 {
            return outside;
        }
        (0..3)
            .map(|k| (q[k] - b.min[k]).min(b.max[k] - q[k]))
            .fold(f64::INFINITY, f64::min)
    };
    const STEPS: usize = 20;
    let side = face % 6;
    let axis = 2 - side / 2;
    let (s, t) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut matching = 0;
    let mut samples = 0;
    for i in 0..=STEPS {
        for j in 0..=STEPS {
            let mut p = [0.0; 3];
            p[axis] = if side % 2 == 1 {
                b.max[axis]
            } else {
                b.min[axis]
            };
            p[s] = b.min[s] + (b.max[s] - b.min[s]) * i as f64 / STEPS as f64;
            p[t] = b.min[t] + (b.max[t] - b.min[t]) * j as f64 / STEPS as f64;
            let along: f64 = (0..3).map(|k| (p[k] - origin[k]) * n[k]).sum();
            let mirrored: [f64; 3] = std::array::from_fn(|k| p[k] - 2.0 * along * n[k]);
            samples += 1;
            let distance = boxes
                .iter()
                .map(|b| from_surface(b, mirrored))
                .fold(f64::INFINITY, f64::min);
            if distance <= tolerance * (1.0 + 1e-9) {
                matching += 1;
            }
        }
    }
    if matching == samples {
        SymmetryClass::Symmetric
    } else if matching == 0 {
        SymmetryClass::Unique
    } else {
        SymmetryClass::Asymmetric
    }
}

// Openings in a box (mitcad#3015).

/// Where a segment enters (true) and leaves what `boxes` fill together, as
/// shares of its length.
fn filled_crossings(boxes: &[BoundingBox], from: [f64; 3], to: [f64; 3]) -> Vec<(f64, bool)> {
    let within = |b: &BoundingBox| -> Option<(f64, f64)> {
        let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
        for i in 0..3 {
            let d = to[i] - from[i];
            if d.abs() < 1e-12 {
                if from[i] < b.min[i] || from[i] > b.max[i] {
                    return None;
                }
                continue;
            }
            let (a, c) = ((b.min[i] - from[i]) / d, (b.max[i] - from[i]) / d);
            t0 = t0.max(a.min(c));
            t1 = t1.min(a.max(c));
        }
        (t0 < t1 && t1 > 0.0 && t0 < 1.0).then_some((t0, t1))
    };
    let mut spans: Vec<(f64, f64)> = boxes.iter().filter_map(within).collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut whole: Vec<(f64, f64)> = Vec::new();
    for (t0, t1) in spans {
        match whole.last_mut() {
            Some(last) if t0 <= last.1 + 1e-12 => last.1 = last.1.max(t1),
            _ => whole.push((t0, t1)),
        }
    }
    let mut out = Vec::new();
    for (t0, t1) in whole {
        if t0 > 0.0 {
            out.push((t0, true));
        }
        if t1 < 1.0 {
            out.push((t1, false));
        }
    }
    out
}

/// A cone of [`MockKernel::shape_cones`], with how far its face reaches from
/// the apex along the axis.
pub type MockCone = (mitcad_model_base::kernel::ConeFace, [f64; 2]);

/// An opening of [`MockKernel::openings`]: its XY rectangle (min, max) and
/// its floor's height (None: through).
pub type MockOpening = ([f64; 2], [f64; 2], Option<f64>);

impl MockKernel {
    /// A face's cylinder, whether or not a setting hides it from
    /// `face_cylinder`: side faces of closed curves and hole walls are
    /// cylinders along z, as wide as the bounds; hole walls are internal.
    fn cylinder_of(&self, shape: &MockShape, face: &FaceName) -> Result<Cylinder, KernelError> {
        if !shape.has_face(face) {
            return Err(KernelError::failed(format!("the body has no face {face}")));
        }
        let on_shape = (shape.history.clone(), face.to_string());
        if let Some(cylinder) = self.shape_cylinders.borrow().get(&on_shape) {
            return Ok(*cylinder);
        }
        // A revolve's side along its axis (mitcad#1632).
        if let Some(cylinder) = self.face_cylinders.borrow().get(&face.to_string()) {
            return Ok(*cylinder);
        }
        // A pattern's copy of a face (`F6:inst1(F4:side(c1))`) is what the
        // face is.
        let mut plain = face;
        while let (true, Some(RoleKey::Face(inner))) = (
            mitcad_model_base::transform::is_copy_role(&plain.role),
            &plain.key,
        ) {
            plain = inner;
        }
        let internal = plain.role.ends_with(".wall");
        let closed = matches!(&plain.key, Some(RoleKey::Segment(s)) if s.ends.is_none());
        // (A cylinder primitive's side has its radius, mitcad#1632.)
        let primitive_side =
            plain.role == "side0" && self.hole_radii.borrow().contains_key(&plain.to_string());
        if !internal && !(plain.role == "side" && closed) && !primitive_side {
            return Err(KernelError::failed(format!(
                "face {face} is not cylindrical"
            )));
        }
        let bounds = shape.bounds.unwrap_or(BoundingBox {
            min: [0.0; 3],
            max: [10.0; 3],
        });
        // An extrusion's side along its direction (`extrusion_axes`,
        // mitcad#1315): from the bounds' end against it, through their
        // middle, as wide as the bounds across it.
        let along = (self.extrusion_axes.get() && plain.role == "side")
            .then(|| {
                self.extrusion_directions
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get(&plain.feature)
                    .copied()
            })
            .flatten()
            .and_then(mitcad_vec3::unit);
        if let Some(d) = along {
            let size: [f64; 3] = std::array::from_fn(|i| bounds.max[i] - bounds.min[i]);
            let length: f64 = (0..3).map(|i| d[i].abs() * size[i]).sum();
            let across = (0..3)
                .min_by(|&a, &b| d[a].abs().total_cmp(&d[b].abs()))
                .unwrap_or(0);
            return Ok(Cylinder {
                axis: Axis {
                    origin: std::array::from_fn(|i| {
                        (bounds.min[i] + bounds.max[i]) / 2.0 - d[i] * length / 2.0
                    }),
                    direction: d,
                },
                radius: size[across] / 2.0,
                length,
                internal,
            });
        }
        // What a modelled thread left of the face (mitcad#628), else the
        // bounds' height.
        let (from, to) = self
            .face_spans
            .borrow()
            .get(&(shape.history.clone(), face.to_string()))
            .copied()
            .unwrap_or((0.0, bounds.max[2] - bounds.min[2]));
        Ok(Cylinder {
            axis: Axis {
                origin: [
                    (bounds.min[0] + bounds.max[0]) / 2.0,
                    (bounds.min[1] + bounds.max[1]) / 2.0,
                    bounds.min[2] + from,
                ],
                direction: [0.0, 0.0, 1.0],
            },
            // (A pattern's copy has its original's radius, mitcad#1262.)
            radius: {
                let radii = self.hole_radii.borrow();
                radii
                    .get(&face.to_string())
                    .or_else(|| radii.get(&plain.to_string()))
                    .copied()
                    .unwrap_or((bounds.max[0] - bounds.min[0]) / 2.0)
            },
            length: to - from,
            internal,
        })
    }

    /// A face's surface as `face_geometry` reads it, else its `face_plane`
    /// (a box's sides with `box_faces`); a face neither describes is a
    /// plane of unknown place (`Other`), as `face_geometries` lists it.
    fn read_surface(&self, shape: &MockShape, face: &FaceName) -> SurfaceGeometry {
        self.face_geometry(shape, face)
            .or_else(|_| {
                self.face_plane(shape, face)
                    .map(|plane| SurfaceGeometry::Plane {
                        origin: plane.origin,
                        normal: plane.normal,
                    })
            })
            .unwrap_or_else(|_| SurfaceGeometry::Other {
                kind: "plane".to_owned(),
            })
    }

    /// Whether every box a shape is made of is a surface body
    /// ([`MockKernel::surface_boxes`]).
    fn is_surface(&self, shape: &MockShape) -> bool {
        let surfaces: usize = self
            .surface_boxes
            .borrow()
            .iter()
            .map(|feature| shape.history.matches(&format!("box({feature}:")).count())
            .sum();
        surfaces > 0 && surfaces == shape.history.matches("box(").count()
    }

    /// [`MockKernel::openings`]: where a vertical segment over an opening
    /// enters and leaves the material under its floor (none through it);
    /// None for other segments.
    fn opening_crossings(
        &self,
        shape: &MockShape,
        from: [f64; 3],
        to: [f64; 3],
    ) -> Option<Vec<(f64, bool)>> {
        let b = shape.bounds?;
        if (0..2).any(|i| (from[i] - to[i]).abs() > 1e-9) || (to[2] - from[2]).abs() < 1e-12 {
            return None;
        }
        let openings = self.openings.borrow();
        let (_, _, floor) = openings.iter().find(|(min, max, _)| {
            (0..2).all(|i| from[i] >= min[i] && from[i] <= max[i])
                && (0..2).all(|i| from[i] >= b.min[i] && from[i] <= b.max[i])
        })?;
        let Some(floor) = floor else {
            return Some(Vec::new());
        };
        let dz = to[2] - from[2];
        let (a, c) = (
            (b.min[2] - from[2]) / dz,
            (floor.min(b.max[2]) - from[2]) / dz,
        );
        let (t0, t1) = (a.min(c), a.max(c));
        let mut out = Vec::new();
        if t0 >= t1 || t1 <= 0.0 || t0 >= 1.0 {
            return Some(out);
        }
        if t0 > 0.0 {
            out.push((t0, true));
        }
        if t1 < 1.0 {
            out.push((t1, false));
        }
        Some(out)
    }

    /// With `copies_by_bounds` and `hollows`: where a segment that is not
    /// along Z crosses the bounds less the hollows, as `points_inside` tells
    /// the points between (mitcad#7246). None otherwise.
    fn hollow_crossings(
        &self,
        shape: &MockShape,
        from: [f64; 3],
        to: [f64; 3],
    ) -> Option<Vec<(f64, bool)>> {
        let hollows = self.hollows.borrow();
        if !self.copies_by_bounds.get()
            || hollows.is_empty()
            || (0..2).all(|i| (from[i] - to[i]).abs() <= 1e-9)
        {
            return None;
        }
        let b = shape.bounds?;
        let within =
            |p: &[f64; 3], b: &BoundingBox| (0..3).all(|i| p[i] > b.min[i] && p[i] < b.max[i]);
        // Every wall the segment may cross, and the state between them.
        let mut walls = vec![0.0, 1.0];
        for b in hollows.iter().chain([&b]) {
            for i in 0..3 {
                let d = to[i] - from[i];
                if d.abs() > 1e-12 {
                    walls.extend([(b.min[i] - from[i]) / d, (b.max[i] - from[i]) / d]);
                }
            }
        }
        walls.retain(|t| (0.0..=1.0).contains(t));
        walls.sort_by(f64::total_cmp);
        walls.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
        let mut state = None;
        let mut out = Vec::new();
        for pair in walls.windows(2) {
            let t = (pair[0] + pair[1]) / 2.0;
            let p: [f64; 3] = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t);
            let inside = within(&p, &b) && !hollows.iter().any(|hollow| within(&p, hollow));
            if state.is_some_and(|before| before != inside) {
                out.push((pair[0], inside));
            }
            state = Some(inside);
        }
        Some(out)
    }
}
