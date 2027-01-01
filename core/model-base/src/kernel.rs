// SPDX-License-Identifier: MIT
//! The geometry kernel interface. The model never touches B-rep data itself;
//! features call these operations, and the OCCT implementation lives in the
//! bridge (`core/ffi-kernel/src/kernel/`). Methods are grouped by operation family.
//! A new family gets methods with a default `Err(KernelError::Unsupported)`,
//! so test kernels only implement what their tests use.

use std::fmt;
use std::sync::Arc;

use crate::analysis::{
    CompareOptions, Comparison, EndCone, Interference, InterferenceCheck, Measurement,
    PhysicalProperties, Ring, Section, Selection, Separation, WithoutRings,
};
use crate::datum::{
    CurveGeometry, Datum, DatumPlane, PathParameter, PathPoint, SurfaceGeometry, SurfacePoint, Vec3,
};
use crate::exchange::{BodyKind, ExportBody, ExportOptions, ImportBody, ReadOptions};
use crate::ids::{EntityUid, FeatureUid};
use crate::instances::Instances;
use crate::profile::{ProfileRegion, SketchFrame};
use crate::topo::{EdgeName, FaceBoundaryRef, FaceName, TopoName, VertexName};
use crate::transform::{Instance, PrimitiveSpec, Transform};
// Sweeps, lofts, pipes, coils, ribs and webs (F3).
use crate::sweeps::{CoilSpec, LoftSpec, PipeSpec, RibSpec, SweepSpec};
// Cancellation inside an operation (P7e).
use crate::monitor::RecomputeMonitor;
// Triangle meshes for 3D printing (3MF export, mitcad#13).
use crate::exchange::{MeshTolerance, TriangleMesh};
// FreeCAD helices (mitcad#4).
use crate::sweeps::HelixSpec;

/// What a name meant before a join merged faces
/// ([`Kernel::edge_before_merge`], [`Kernel::face_before_merge`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeforeMerge<T> {
    /// The place that holds it now, by the name the shape gives it.
    pub name: T,
    /// Which of the `parts` the name meant, from 0.
    pub part: usize,
    /// How many places of before the merge made one; 1 where it is the same
    /// place as then.
    pub parts: usize,
    /// Which of the shape's merges counted the parts: only parts of one merge
    /// are different ones.
    pub merge: usize,
}

/// A kernel goes to the threads that evaluate features beside a recompute
/// or an import ([`Kernel::fork`], mitcad#95, mitcad#842), so it is `Send`,
/// and those threads share its shapes, so they are `Send + Sync`. A job that
/// outlives the call that prepared it keeps a fork and shapes (an airflow
/// study's solve, mitcad#6426), so neither borrows anything.
pub trait Kernel: Send + 'static {
    /// A kernel-owned shape with face names (see [`crate::topo`]). Cloning
    /// must be cheap (a shared handle); shapes are never modified.
    type Shape: Clone + Send + Sync + 'static;

    /// Where the model's and its api's generic code for this kernel is
    /// compiled ([`crate::instances`]).
    type Instances: Instances;

    /// Has the program keep the tables of a kernel whose code is compiled
    /// [`crate::instances::Elsewhere`]; called when one is first missing.
    fn keep_instances()
    where
        Self: Sized,
    {
    }

    // Named material domains, exact trimming and chart reconstruction.
    fn sheet_trim_domain(
        &self,
        _spec: &crate::sheet_charts::SheetTrimSpec<'_>,
    ) -> Result<crate::sheet_charts::SheetTrimResult, KernelError> {
        Err(KernelError::Unsupported("sheet domain trimming"))
    }

    fn sheet_shape(
        &self,
        _spec: &crate::sheet_charts::SheetShapeSpec<'_>,
        _prefix: &str,
    ) -> Result<crate::sheet_charts::SheetGeometry<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("sheet shape construction"))
    }

    // Profiles and extrusion.

    /// Sweeps the regions along the direction between the offsets; faces
    /// are named `<feature>:side(<segment>)`, `start(<region>)` and
    /// `end(<region>)`. Touching regions fuse; the result may hold several
    /// solids.
    fn extrude(&self, spec: &ExtrudeSpec<'_>) -> Result<Self::Shape, KernelError>;

    /// The faces of regions, for display.
    fn profile(
        &self,
        _frame: &SketchFrame,
        _regions: &[ProfileRegion],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("profile display"))
    }

    // Solids and booleans.

    /// The solids of a shape with their face names, in a deterministic
    /// geometric order.
    fn solids(&self, shape: &Self::Shape) -> Result<Vec<Self::Shape>, KernelError>;

    /// Join, Cut or Intersect of a tool with target bodies (see
    /// [`BooleanOutput`]).
    fn boolean(
        &self,
        op: BooleanOp,
        targets: &[&Self::Shape],
        tool: &Self::Shape,
    ) -> Result<BooleanOutput<Self::Shape>, KernelError>;

    // Fillets and chamfers (edge sets, F2).

    /// Rounds the edge sets. New faces are named `<feature>:fillet(<edge>)`
    /// (also along the edges a tangent chain adds) and
    /// `<feature>:corner(<vertex>)`. Without rolling ball corners, a vertex
    /// where three rounded edges meet gets a setback corner. Where curvature
    /// continuous chains meet other rounded edges, every edge there
    /// rounded, a curvature continuous corner patch closes the corner
    /// (mitcad#2332); asymmetric sets whose chains meet other rounded edges
    /// are unsupported.
    fn fillet(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        sets: &[FilletSet<'_>],
        rolling_ball_corners: bool,
    ) -> Result<Self::Shape, KernelError>;

    /// Bevels the edge sets; new faces are `<feature>:chamfer(<edge>)` and
    /// `<feature>:corner(<vertex>)`. The corner type shapes the vertices
    /// where three or more bevelled edges meet (a miter corner has no face
    /// of its own).
    fn chamfer(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _sets: &[Chamfer<'_>],
        _corner: ChamferCorner,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("chamfer"))
    }

    // Face operations (F2): shell, draft, offset, delete, replace, split.
    // Errors whose message starts with "unsupported:" mark options the
    // kernel lacks (the importer falls back to the stored body).

    /// Hollows the body. The outside of the wall keeps the face names; new
    /// faces are `<feature>:offset(<face>)` inside the wall,
    /// `<feature>:offset_cap(<face>)` where a removed face was, and
    /// `<feature>:offset(<edge or vertex>)` for rounded joins.
    fn shell(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _spec: &ShellSpec<'_>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("shell"))
    }

    /// Tilts faces about the fixed plane (see [`DraftSpec`]); they keep
    /// their names, pieces split at the plane get `#k`.
    fn draft(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _spec: &DraftSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("draft"))
    }

    /// Moves faces along their normals (positive out of the material); the
    /// neighbours follow along their own surfaces. The faces keep their names.
    /// With `tangent_chain` the faces joined to them through smooth edges
    /// move too, as [`Kernel::replace_faces`] takes them (mitcad#2438).
    fn offset_faces(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _faces: &[FaceName],
        _distance: f64,
        _tangent_chain: bool,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("offset faces"))
    }

    /// Removes faces and heals the body by extending their neighbours.
    fn delete_faces(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _faces: &[FaceName],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("delete face"))
    }

    /// Replaces faces with a target (a plane, a face or a body's faces, of
    /// any surface type); the neighbours extend or shorten to it, and the
    /// new face is `<feature>:replace(<face>)`.
    fn replace_faces(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _faces: &[FaceName],
        _target: &ToolInput<'_, Self::Shape>,
        _tangent_chain: bool,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("replace face"))
    }

    /// Splits the body into its solids ([`Kernel::split_sheet`] splits a
    /// surface body), ordered along a planar tool's normal
    /// (else geometrically); the cut faces are `<feature>:split` or
    /// `<feature>:split(<tool face>)`. Fails unless the tool divides it.
    fn split_body(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _tool: &ToolInput<'_, Self::Shape>,
        _extend: bool,
    ) -> Result<Vec<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("split body"))
    }

    /// Splits a surface body ([`BodyKind::Sheet`]) as [`Kernel::split_body`]
    /// splits a solid (mitcad#8127): an open sheet for each group of faces the
    /// tool leaves joined, uncapped, in the same order. Fails unless the tool
    /// divides it.
    fn split_sheet(
        &self,
        _body: &Self::Shape,
        _tool: &ToolInput<'_, Self::Shape>,
        _extend: bool,
    ) -> Result<Vec<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("splits of a surface body"))
    }

    /// Splits faces along the tool; the pieces keep the name with `#k`.
    fn split_faces(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _faces: &[FaceName],
        _tool: &ToolInput<'_, Self::Shape>,
        _extend: bool,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("split face"))
    }

    // Queries.

    /// The number of edges a name resolves to: all edges between matching
    /// faces, or one with `#k`.
    fn count_edges(&self, shape: &Self::Shape, edge: &EdgeName) -> usize;

    /// The number of faces a name resolves to (all pieces without `#k`).
    fn count_faces(&self, _shape: &Self::Shape, _face: &FaceName) -> Result<usize, KernelError> {
        Err(KernelError::Unsupported("face lookup"))
    }

    fn faces(&self, _shape: &Self::Shape) -> Result<Vec<FaceInfo>, KernelError> {
        Err(KernelError::Unsupported("face listing"))
    }

    fn edges(&self, _shape: &Self::Shape) -> Result<Vec<EdgeInfo>, KernelError> {
        Err(KernelError::Unsupported("edge listing"))
    }

    fn mass_properties(&self, _shape: &Self::Shape) -> Result<MassProperties, KernelError> {
        Err(KernelError::Unsupported("mass properties"))
    }

    /// The tight box of the shape's trimmed faces, not of their surfaces
    /// beyond their boundaries (mitcad#2020); `enclosing_box` is the
    /// quicker, looser one. None for an empty shape.
    fn bounding_box(&self, _shape: &Self::Shape) -> Result<Option<BoundingBox>, KernelError> {
        Err(KernelError::Unsupported("bounding boxes"))
    }

    /// A box that holds the shape, not necessarily the tight one: for
    /// tests of whether shapes can meet. Kernels where the tight box is
    /// costly on bodies of many curved faces give a cheaper one.
    fn enclosing_box(&self, shape: &Self::Shape) -> Result<Option<BoundingBox>, KernelError> {
        self.bounding_box(shape)
    }

    // Imported bodies and data exchange (base features, import, export).

    /// A body from B-rep data ([`Kernel::brep_data`]) with face i named
    /// `<feature>:import(<first_face + i>)` in the kernel's face order, and
    /// its number of faces.
    fn import_brep(
        &self,
        _feature: FeatureUid,
        _data: &[u8],
        _first_face: u32,
    ) -> Result<(Self::Shape, u32), KernelError> {
        Err(KernelError::Unsupported("imported bodies"))
    }

    /// The B-rep data of a shape (without face names).
    fn brep_data(&self, _shape: &Self::Shape) -> Result<Vec<u8>, KernelError> {
        Err(KernelError::Unsupported("B-rep data"))
    }

    /// One shape holding several, with their face names.
    fn compound(&self, _shapes: &[Self::Shape]) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("compounds"))
    }

    fn body_kind(&self, _shape: &Self::Shape) -> Result<BodyKind, KernelError> {
        Err(KernelError::Unsupported("body kinds"))
    }

    /// The bodies of a STEP, IGES, BRep, STL or OBJ file (by extension), in
    /// millimetres.
    fn read_file(
        &self,
        _path: &str,
        _options: &ReadOptions,
    ) -> Result<Vec<ImportBody<Self::Shape>>, KernelError> {
        Err(KernelError::Unsupported("reading files"))
    }

    /// Writes bodies to a file of `options.format`, each once per placement
    /// ([`ExportBody::placements`]; STEP as the instances of a part in an
    /// assembly) or once as it is without placements.
    fn write_file(
        &self,
        _path: &str,
        _bodies: &[ExportBody<'_, Self::Shape>],
        _options: &ExportOptions,
    ) -> Result<(), KernelError> {
        Err(KernelError::Unsupported("writing files"))
    }

    // Transforms, patterns, mirrors, combine and primitives (F4).

    /// A copy of the shape mapped by `transform`: a rigid motion, a mirror
    /// or a scale (a non-uniform scale turns curved faces into B-splines).
    /// Face names stay, or `instance` renames every face (see [`Instance`]).
    fn transform_shape(
        &self,
        _shape: &Self::Shape,
        _transform: &Transform,
        _instance: Option<Instance>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("transforms"))
    }

    /// The shape moved by `transform` for a Move (mitcad#838): a rotation
    /// and a translation as a location on the same shape, whose faces keep
    /// the display meshes they have, so the view meshes nothing again; the
    /// input is not changed. A kernel without locations moves a copy, as
    /// [`Kernel::transform_shape`] does (the same geometry and names).
    fn move_shape(
        &self,
        shape: &Self::Shape,
        transform: &Transform,
        instance: Option<Instance>,
    ) -> Result<Self::Shape, KernelError> {
        self.transform_shape(shape, transform, instance)
    }

    /// The union of the shapes with their face names: one shape of one or
    /// more solids (disjoint shapes stay separate solids).
    fn unite(&self, _shapes: &[&Self::Shape]) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("unions"))
    }

    /// The closed solid that faces of a body bound together with caps
    /// across the openings where they meet the rest of the body (planes, or
    /// the body's own surface beside an opening that does not lie in a
    /// plane, mitcad#3002), for
    /// patterns and mirrors of faces. The faces keep their names. Join when
    /// the solid is material of the body (a boss), Cut when it is empty (a
    /// pocket or a hole).
    fn face_tool(
        &self,
        _body: &Self::Shape,
        _faces: &[FaceName],
    ) -> Result<(Self::Shape, BooleanOp), KernelError> {
        Err(KernelError::Unsupported("patterns of faces"))
    }

    /// A box, cylinder, sphere or torus with faces `<feature>:bottom`, `top`
    /// and `side<i>` (see [`PrimitiveShape`]).
    fn primitive(&self, _spec: &PrimitiveSpec) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("primitives"))
    }

    // Construction geometry (F5): analytic descriptions of named faces,
    // edges and vertices for datums and references (see `crate::datum`).
    // A name must resolve to one sub-shape, except that the pieces of a
    // split face may be named together when they lie on one surface.

    fn face_geometry(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
    ) -> Result<SurfaceGeometry, KernelError> {
        Err(KernelError::Unsupported("face geometry"))
    }

    fn edge_geometry(
        &self,
        _shape: &Self::Shape,
        _edge: &EdgeName,
    ) -> Result<CurveGeometry, KernelError> {
        Err(KernelError::Unsupported("edge geometry"))
    }

    fn vertex_point(
        &self,
        _shape: &Self::Shape,
        _vertex: &VertexName,
    ) -> Result<Vec3, KernelError> {
        Err(KernelError::Unsupported("vertex positions"))
    }

    /// The name now of the vertex that `vertex` meant before the join that
    /// made the shape merged faces of different bodies into one
    /// (mitcad#8151, W-663). None where it meant no vertex or several then,
    /// or one that the merge took away. `joined` are those faces of the name
    /// that are pieces (`#k`) of a face that is one again: a piece that was
    /// none before the merge either stands for the whole face there.
    fn vertex_before_merge(
        &self,
        _shape: &Self::Shape,
        _vertex: &VertexName,
        _joined: &[crate::topo::FaceName],
    ) -> Result<Option<VertexName>, KernelError> {
        Err(KernelError::Unsupported("vertices before a merge"))
    }

    /// What `edge` meant before that merge (W-768): the edge now that holds
    /// it, the same edge or a longer one the merge joined it into. With `#k`
    /// the edge that had this number then. None where the name meant no edge
    /// or several then, or its edge is gone.
    fn edge_before_merge(
        &self,
        _shape: &Self::Shape,
        _edge: &EdgeName,
    ) -> Result<Option<BeforeMerge<EdgeName>>, KernelError> {
        Err(KernelError::Unsupported("vertices before a merge"))
    }

    /// What `face` meant before that merge (W-768): the face now that holds
    /// it. None where the name meant no face or several then.
    fn face_before_merge(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
    ) -> Result<Option<BeforeMerge<FaceName>>, KernelError> {
        Err(KernelError::Unsupported("vertices before a merge"))
    }

    /// The two vertices of one named open edge. The indices identify
    /// topological vertices within this shape, even if positions coincide.
    fn edge_vertices(
        &self,
        _shape: &Self::Shape,
        _edge: &EdgeName,
    ) -> Result<[(usize, Vec3); 2], KernelError> {
        Err(KernelError::Unsupported("edge vertices"))
    }

    /// A point of a path: the edges joined in the order given, running from
    /// the free end of the first edge.
    fn path_point(
        &self,
        _shape: &Self::Shape,
        _edges: &[EdgeName],
        _at: PathParameter,
    ) -> Result<PathPoint, KernelError> {
        Err(KernelError::Unsupported("paths"))
    }

    /// The point of the face (any piece of the name) nearest to `near`,
    /// with the outward normal there.
    fn face_point_normal(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
        _near: Vec3,
    ) -> Result<SurfacePoint, KernelError> {
        Err(KernelError::Unsupported("face normals"))
    }

    /// A shape showing a datum: a square face of side `size` centred on a
    /// plane's origin, an edge of length `size` centred on an axis's
    /// origin, or a vertex.
    fn datum_shape(&self, _datum: &Datum, _size: f64) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("datum display"))
    }

    // Analysis (F5): physical properties, measurement, interference,
    // sections and comparison (see `crate::analysis` for units).

    /// Density in g/cm³.
    fn physical_properties(
        &self,
        _shape: &Self::Shape,
        _density: f64,
    ) -> Result<PhysicalProperties, KernelError> {
        Err(KernelError::Unsupported("physical properties"))
    }

    fn measure(&self, _selection: &Selection<'_, Self::Shape>) -> Result<Measurement, KernelError> {
        Err(KernelError::Unsupported("measurement"))
    }

    fn measure_between(
        &self,
        _a: &Selection<'_, Self::Shape>,
        _b: &Selection<'_, Self::Shape>,
    ) -> Result<Separation, KernelError> {
        Err(KernelError::Unsupported("measurement"))
    }

    /// Symmetric Hausdorff distance of two bounded convex planar polygon
    /// faces. `None` means the exact maximum is unavailable for this geometry.
    /// The minimum distance remains available through `measure_between`.
    fn maximum_face_gap(
        &self,
        _a: &Selection<'_, Self::Shape>,
        _b: &Selection<'_, Self::Shape>,
    ) -> Result<Option<f64>, KernelError> {
        Err(KernelError::Unsupported("maximum face gap"))
    }

    /// Every pair of bodies that overlap by more than `min_volume` (mm³),
    /// and the pairs whose overlap could not be computed (mitcad#6392);
    /// bodies that only touch do not interfere.
    fn interference_check(
        &self,
        _bodies: &[&Self::Shape],
        _min_volume: f64,
    ) -> Result<InterferenceCheck<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("interference"))
    }

    /// The pairs of [`Kernel::interference_check`] for a caller that needs
    /// every pair's answer: a pair whose overlap could not be computed is a
    /// failure, never no overlap.
    fn interferences(
        &self,
        bodies: &[&Self::Shape],
        min_volume: f64,
    ) -> Result<Vec<Interference<Self::Shape>>, KernelError> {
        let found = self.interference_check(bodies, min_volume)?;
        if found.uncomputed.is_empty() {
            Ok(found.pairs)
        } else {
            Err(KernelError::failed(
                "the overlap of two of the bodies could not be computed",
            ))
        }
    }

    fn section(
        &self,
        _shape: &Self::Shape,
        _plane: &DatumPlane,
    ) -> Result<Section<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("sections"))
    }

    /// The shape without the half-space on the plane's normal side, as
    /// section analysis shows it; the shape itself when the plane leaves it
    /// whole.
    fn clip(&self, _shape: &Self::Shape, _plane: &DatumPlane) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("sections"))
    }

    /// The shapes together (A) against the bodies of a STEP file (B).
    fn compare_step(
        &self,
        _shapes: &[&Self::Shape],
        _path: &str,
        _options: &CompareOptions,
    ) -> Result<Comparison, KernelError> {
        Err(KernelError::Unsupported("comparison with STEP files"))
    }

    // Profile features (F1): extrude options, revolve, hole, thread, and the
    // geometry of the faces and edges they refer to.

    /// The extrude feature (see [`ExtrudeFeatureSpec`]). The default
    /// handles what [`Kernel::extrude`] can: distances from a start offset,
    /// without tapers or thin walls.
    fn extrude_feature(
        &self,
        spec: &ExtrudeFeatureSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        simple_extrude(self, spec)
    }

    /// Turns regions about an axis (see [`RevolveSpec`]).
    fn revolve(&self, _spec: &RevolveSpec<'_, Self::Shape>) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("revolve"))
    }

    /// The tool a hole feature cuts with (see [`HoleSpec`]).
    fn hole_tool(&self, _spec: &HoleSpec<'_, Self::Shape>) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("holes"))
    }

    /// The body with threads built on cylindrical faces (see [`ThreadSpec`]).
    fn modeled_thread(
        &self,
        _body: &Self::Shape,
        _spec: &ThreadSpec<'_>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("modeled threads"))
    }

    /// The middle of a planar face (all pieces of a split one) on its
    /// plane, with the normal pointing out of the material: where holes
    /// start and alignments put a face. Frames of faces come from
    /// [`Kernel::face_geometry`] and `DatumPlane::on_plane`.
    fn face_plane(&self, _shape: &Self::Shape, _face: &FaceName) -> Result<Plane, KernelError> {
        Err(KernelError::Unsupported("face planes"))
    }

    fn face_cylinder(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
    ) -> Result<Cylinder, KernelError> {
        Err(KernelError::Unsupported("face cylinders"))
    }

    // Projected geometry (S1).

    /// The curves of what a name resolves to, in model space: an edge's
    /// curve (every edge for a name without `#k`), a face's boundary edges
    /// or a vertex's point. Empty when the shape has nothing by that name.
    fn curves_of(
        &self,
        _shape: &Self::Shape,
        _name: &TopoName,
    ) -> Result<Vec<Curve3>, KernelError> {
        Err(KernelError::Unsupported("edge geometry"))
    }

    /// The persistent, non-degenerate boundary edges of a planar face, including
    /// every piece of a split face without their shared internal edges.
    /// Curves use the body's model space, as [`Kernel::curves_of`]; occurrence transforms
    /// belong to the caller. Empty when the face name does not resolve.
    fn face_boundary(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
    ) -> Result<Vec<(FaceBoundaryRef, Curve3)>, KernelError> {
        Err(KernelError::Unsupported("named face boundaries"))
    }

    // .f3d import (T1): replayed bodies against the file's.

    /// The distance of each point from the shape's boundary (its faces),
    /// mm: zero on a face, positive inside and outside; within 1e-5 of a
    /// face, the distance to that face (another may be nearer still). A
    /// face without a surface (a mesh body's triangles) does not measure:
    /// a point no other face measures has the infinite distance, "could not
    /// be measured" (mitcad#2294).
    fn boundary_distances(
        &self,
        _shape: &Self::Shape,
        _points: &[Vec3],
    ) -> Result<Vec<f64>, KernelError> {
        Err(KernelError::Unsupported("distances to faces"))
    }

    /// Whether each point lies inside the shape's solids (on the boundary
    /// counts as outside).
    fn points_inside(
        &self,
        _shape: &Self::Shape,
        _points: &[Vec3],
    ) -> Result<Vec<bool>, KernelError> {
        Err(KernelError::Unsupported("point classification"))
    }

    /// The number of faces of a shape, without measuring them (T1: body
    /// signatures).
    fn face_count(&self, shape: &Self::Shape) -> Result<usize, KernelError> {
        self.faces(shape).map(|f| f.len())
    }

    /// The number of edges of a shape, without measuring them
    /// (mitcad#6594: a body's row and the report count them).
    fn edge_count(&self, shape: &Self::Shape) -> Result<usize, KernelError> {
        self.edges(shape).map(|e| e.len())
    }

    /// Every named edge's middle (half its length along it from its
    /// start) with the unit tangent there and its length, in the shape's
    /// edge order (T1d: the edges a fillet consumed). The default asks
    /// [`Kernel::path_point`] edge by edge.
    fn edge_middles(&self, shape: &Self::Shape) -> Result<Vec<EdgeMiddle>, KernelError> {
        let mut middles = Vec::new();
        for edge in self.edges(shape)? {
            let Some(name) = edge.name else {
                continue;
            };
            let Ok(parsed) = name.parse::<EdgeName>() else {
                continue;
            };
            let at = PathParameter::Fraction(0.5);
            if let Ok(p) = self.path_point(shape, std::slice::from_ref(&parsed), at) {
                middles.push(EdgeMiddle {
                    name,
                    point: p.point,
                    tangent: p.tangent,
                    length: edge.length,
                });
            }
        }
        Ok(middles)
    }

    /// The shapes `a` together against the shapes `b` together, as
    /// [`Kernel::compare_step`] compares with a file (`step_bodies` stays
    /// empty).
    fn compare_shapes(
        &self,
        _a: &[&Self::Shape],
        _b: &[&Self::Shape],
        _options: &CompareOptions,
    ) -> Result<Comparison, KernelError> {
        Err(KernelError::Unsupported("comparison of bodies"))
    }

    // Sweeps, lofts, pipes, coils, ribs and webs (F3; inputs in
    // `crate::sweeps`).

    /// Profiles swept along a path (see [`SweepSpec`]).
    fn sweep(&self, _spec: &SweepSpec<'_>) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("sweeps"))
    }

    /// A solid through sections (see [`LoftSpec`]).
    fn loft(&self, _spec: &LoftSpec<'_, Self::Shape>) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("lofts"))
    }

    /// A section swept along a path (see [`PipeSpec`]).
    fn pipe(&self, _spec: &PipeSpec<'_>) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("pipes"))
    }

    /// A helix or a spiral with a section (see [`CoilSpec`]).
    fn coil(&self, _spec: &CoilSpec) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("coils"))
    }

    /// The tool of a rib or a web (see [`RibSpec`]).
    fn rib(&self, _spec: &RibSpec<'_, Self::Shape>) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("ribs and webs"))
    }

    // Sketch text (P3).

    /// The glyph outlines of a text's characters (see [`FontGlyphs`]).
    fn font_glyphs(&self, _request: &FontRequest<'_>) -> Result<FontGlyphs, KernelError> {
        Err(KernelError::Unsupported("sketch text"))
    }

    // Model warnings (P9).

    /// What the geometry gave up to build a shape (a fillet built as
    /// rings); the feature shows them as warnings, yellow in the timeline.
    /// None for most shapes.
    fn notes(&self, _shape: &Self::Shape) -> Vec<String> {
        Vec::new()
    }

    // Replace face of curved faces (P5): its .f3d import.

    /// Points inside every named face, spread over it, in the shape's face
    /// order: the faces whose points the next history state no longer has
    /// on its faces are the ones a replace face replaced.
    fn face_points(&self, _shape: &Self::Shape) -> Result<Vec<FacePoints>, KernelError> {
        Err(KernelError::Unsupported("points inside faces"))
    }

    // The result store (P7d): computed shapes kept on disk.

    /// The shape as bytes with its face names, notes and what it measured
    /// of itself, for [`Kernel::shape_from_bytes`] of the same build.
    fn shape_bytes(&self, _shape: &Self::Shape) -> Result<Vec<u8>, KernelError> {
        Err(KernelError::Unsupported("storing shapes"))
    }

    /// A shape from [`Kernel::shape_bytes`]; damaged bytes are an error.
    fn shape_from_bytes(&self, _bytes: &[u8]) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("reading stored shapes"))
    }

    /// The memory a shape takes, estimated in bytes, for the memory cache's
    /// budget; parts it shares with other shapes are counted too. 0 when
    /// the kernel cannot tell.
    fn shape_memory(&self, _shape: &Self::Shape) -> u64 {
        0
    }

    // Cancellation inside an operation (P7e).

    /// Runs `f`, one evaluation of a recompute with a monitor: the kernel's
    /// long operations on this thread may stop early once `monitor` is
    /// cancelled, failing; the recompute then drops what the evaluation
    /// returned (`crate::monitor`). Kernels whose operations do not stop
    /// just run `f`.
    fn interruptible<R>(&self, _monitor: &Arc<RecomputeMonitor>, f: impl FnOnce() -> R) -> R {
        f()
    }

    // FreeCAD import (.FCStd): elements by FreeCAD's index names.

    /// The face, edge or vertex `index` (from 0) of a shape in OCCT's
    /// `TopExp::MapShapes` order, which FreeCAD's `Face<n>`, `Edge<n>` and
    /// `Vertex<n>` count from 1: its name (None where its faces have none)
    /// and its curves, as [`Kernel::curves_of`] gives them for the name (a
    /// face's boundary edges, an edge's curve, a vertex's point). None when
    /// the shape has fewer.
    fn indexed_element(
        &self,
        _shape: &Self::Shape,
        _kind: ElementKind,
        _index: usize,
    ) -> Result<Option<IndexedElement>, KernelError> {
        Err(KernelError::Unsupported("elements by index"))
    }

    // Triangle meshes for 3D printing (3MF export, mitcad#13).

    /// The body as one triangle mesh in millimetres, triangulated within
    /// the tolerance without changing the shape: vertices shared by the
    /// triangles that meet there, so a solid's mesh is closed, and triangles
    /// counter-clockwise seen from outside. A mesh body's own triangles as
    /// they are.
    fn triangle_mesh(
        &self,
        _shape: &Self::Shape,
        _tolerance: &MeshTolerance,
    ) -> Result<TriangleMesh, KernelError> {
        Err(KernelError::Unsupported("triangle meshes"))
    }

    /// [`Kernel::triangle_mesh`] measured: each face's triangles are held
    /// against its surface and split where they are more than twice the
    /// tolerance's deviation off it, which the mesher leaves on some
    /// free-form faces. For toolpaths, which cut what the mesh says.
    fn measured_triangle_mesh(
        &self,
        shape: &Self::Shape,
        tolerance: &MeshTolerance,
    ) -> Result<TriangleMesh, KernelError> {
        self.triangle_mesh(shape, tolerance)
    }

    // FreeCAD helices (mitcad#4; the input in `crate::sweeps`).

    /// A profile turned about an axis as it moves along it (see
    /// [`HelixSpec`]).
    fn helix(&self, _spec: &HelixSpec<'_, Self::Shape>) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("helices"))
    }

    // Segment crossings (the `.f3d` import's thread angles, mitcad#68).

    /// Where the segment from `from` to `to` crosses the shape's faces, in
    /// order along it: the fraction of the way, and whether it enters the
    /// material there (else it leaves it). Where it only touches a face is
    /// left out. Much quicker than classifying points near spline faces
    /// ([`Kernel::points_inside`]): only the faces near the segment are
    /// intersected.
    fn segment_crossings(
        &self,
        _shape: &Self::Shape,
        _from: Vec3,
        _to: Vec3,
    ) -> Result<Vec<(f64, bool)>, KernelError> {
        Err(KernelError::Unsupported("segment crossings"))
    }

    // Removed material (the import's history-based guesses, mitcad#85).

    /// `before` minus `after` for two near copies of a body (a replayed
    /// body and the one stored for its next history state), as the pieces
    /// of [`Kernel::boolean`]'s cut: worked out only where the two differ
    /// by more than `slack` mm, so that the faces both have, nearly but not
    /// exactly, are not intersected (a boolean of the whole bodies can take
    /// minutes on free-form faces). Material within `slack` of the faces
    /// both have is left out.
    fn removed_material(
        &self,
        _before: &Self::Shape,
        _after: &Self::Shape,
        _slack: f64,
    ) -> Result<Vec<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("removed material"))
    }

    // Near copies joined (mirrors of nearly symmetric bodies, mitcad#88).

    /// The join of `body` with a near copy of it (the mirror image of a
    /// nearly symmetric body), as [`Kernel::boolean`]'s join of the one
    /// target `body`: worked out only where the two differ by more than
    /// `slack` mm, so that the faces both have, nearly but not exactly, are
    /// not intersected (a boolean of the whole shapes can take minutes on
    /// free-form faces and often goes wrong there). Material of the copy
    /// within `slack` of the body's faces is left out; where no face
    /// differs by more, the result is the body. None when `copy` is not a
    /// near copy of `body` (more than half the faces of either differ from
    /// the other's): the caller joins the whole shapes.
    fn join_near_copy(
        &self,
        _body: &Self::Shape,
        _copy: &Self::Shape,
        _slack: f64,
    ) -> Result<Option<BooleanOutput<Self::Shape>>, KernelError> {
        Err(KernelError::Unsupported("joins of near copies"))
    }

    // Every face's and edge's geometry at once (the `.f3d` import's joint
    // sides on large bodies, mitcad#87).

    /// Each face's names (as [`Kernel::faces`]) and surface (as
    /// [`Kernel::face_geometry`], but `Other` for surfaces that are not
    /// planes, cylinders, cones, spheres or tori, planar splines too), in
    /// one pass instead of finding each face by its name.
    fn face_geometries(
        &self,
        _shape: &Self::Shape,
    ) -> Result<Vec<(Vec<String>, SurfaceGeometry)>, KernelError> {
        Err(KernelError::Unsupported("face geometries"))
    }

    /// Each edge's name (as [`Kernel::edges`]) and curve (as
    /// [`Kernel::edge_geometry`]; `Other` for degenerate edges), in one
    /// pass.
    fn edge_geometries(
        &self,
        _shape: &Self::Shape,
    ) -> Result<Vec<(Option<String>, CurveGeometry)>, KernelError> {
        Err(KernelError::Unsupported("edge geometries"))
    }

    // Definitions evaluated in parallel (the .f3d import, mitcad#95).

    /// A kernel for another thread that evaluates features on this
    /// kernel's shapes at the same time as this one (the model's
    /// `Document::fork`):
    /// its own settings and state, the same geometry. None (the default)
    /// when the kernel cannot work on another thread: the caller then
    /// evaluates on this one.
    fn fork(&self) -> Option<Self>
    where
        Self: Sized,
    {
        None
    }

    // A shape's validity (the `.ipt` import's replayed bodies, mitcad#60).

    /// Whether the geometry kernel's checker finds the shape valid.
    fn is_valid(&self, _shape: &Self::Shape) -> Result<bool, KernelError> {
        Err(KernelError::Unsupported("validity checks"))
    }

    // An operation's new faces (the `.f3d` import's geometric check of an
    // item's change, mitcad#138).

    /// The faces of `after` that none of the shapes `before` has: the faces
    /// an operation made or changed. A face counts as one `before` has when
    /// it is the same face, or one on the same kind of surface with the same
    /// area and centre (a body rebuilt from the same data). Each with its
    /// area and up to `count` points spread over it (the middles of the
    /// cells of a grid over its parameters that lie inside it), in the
    /// shape's face order.
    fn new_faces(
        &self,
        _before: &[&Self::Shape],
        _after: &Self::Shape,
        _count: usize,
    ) -> Result<Vec<NewFace>, KernelError> {
        Err(KernelError::Unsupported("new faces"))
    }

    // Measures of other programs' integration (the FreeCAD import's
    // reference check, mitcad#139).

    /// The volume, area and centre a shape has with the geometry kernel's
    /// plain fixed-point integration of every face, as other programs on
    /// the same kernel measure it ([`Kernel::mass_properties`] integrates
    /// some faces more exactly): the volume of its solids (each positive),
    /// the centre of the solids by volume, else of the faces by area.
    fn fixed_point_properties(&self, _shape: &Self::Shape) -> Result<MassProperties, KernelError> {
        Err(KernelError::Unsupported("fixed-point measures"))
    }

    /// The volume integral of all the shape's faces, each by its
    /// orientation, about the point `at` (a third of the integral of
    /// `(p - at) · n` over the faces): a closed shell's volume about any
    /// point; for an open sheet it changes sign with the faces' orientation,
    /// so it tells which way they face (mitcad#3448).
    fn signed_volume_about(&self, _shape: &Self::Shape, _at: [f64; 3]) -> Result<f64, KernelError> {
        Err(KernelError::Unsupported("signed volume"))
    }

    /// The mean of the shape's vertex points, each counted as often as the
    /// shape's edges use it (the point the geometry kernel's plain volume
    /// integration takes the faces' volume about, which for an open sheet
    /// is the volume other programs report, mitcad#3448); None for a shape
    /// without vertices.
    fn vertex_mean(&self, _shape: &Self::Shape) -> Result<Option<[f64; 3]>, KernelError> {
        Err(KernelError::Unsupported("vertex mean"))
    }

    // Sweeps along guide surfaces (mitcad#157; the input in `crate::sweeps`).

    /// A sweep whose profile turns with the normal of the faces its path
    /// lies on (see [`crate::sweeps::GuideSurface`]); `spec.guide` is None
    /// and its twist and taper are not used.
    fn surface_sweep(
        &self,
        _spec: &SweepSpec<'_>,
        _surfaces: &[crate::sweeps::GuideSurface<'_, Self::Shape>],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("sweeps along guide surfaces"))
    }

    // Shaded meshes of faces (USDZ export, mitcad#123).

    /// The body's faces triangulated within the tolerance without changing
    /// the shape, for display: each face its own vertices with unit normals
    /// out of the body (the surface's), so edges stay sharp and curved
    /// faces smooth; triangles counter-clockwise seen from outside, face by
    /// face in the order [`Kernel::faces`] lists the faces. A mesh body's
    /// triangles faceted, each with its own vertices.
    fn face_meshes(
        &self,
        _shape: &Self::Shape,
        _tolerance: &MeshTolerance,
    ) -> Result<crate::exchange::FaceMeshes, KernelError> {
        Err(KernelError::Unsupported("face meshes"))
    }

    // Crossings of several segments (the `.f3d` import's probes, mitcad#181).

    /// [`Kernel::segment_crossings`] of several segments at once (each
    /// face's set-up made once for all of them), in their order.
    fn segments_crossings(
        &self,
        _shape: &Self::Shape,
        _segments: &[(Vec3, Vec3)],
    ) -> Result<Vec<Vec<(f64, bool)>>, KernelError> {
        Err(KernelError::Unsupported("crossings of several segments"))
    }

    // The faces a run of features made, copied by a pattern's optimized
    // compute option.

    /// What features did to a body: the material `after` has and `before`
    /// lacks, and the material `before` has and `after` lacks, as closed
    /// solids bounded by the faces the features made (the unchanged faces
    /// of the two bodies coincide and are the solids' seam with the body).
    /// Joined to (or cut from) a body at another place, a moved solid
    /// gives that body the features' faces there. Face names carry through
    /// from both bodies; slivers along the faces the two share are left
    /// out. Both empty when the bodies do not differ. Added material is
    /// made of `after`'s own faces where it can be (mitcad#3815): the faces
    /// the features made, closed by the part of the face of the body they
    /// stand on, so a rounding that leaves that face tangentially keeps its
    /// exact area.
    fn feature_changes(
        &self,
        _before: &Self::Shape,
        _after: &Self::Shape,
    ) -> Result<FeatureChanges<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("the faces of features"))
    }

    /// The parts of copies of added material that stand on `body`: each
    /// copy is a solid with its seam moved to the same place
    /// ([`AddedMaterial`]). The material over a part of a planar seam
    /// face that no planar face of the body lies under (coplanar, facing
    /// it) is cut off, along the seam's normal; a copy whose seam lies
    /// wholly on the body's faces is as it is, one with nothing under it
    /// is None; a copy without a seam is as it is.
    fn supported_copies(
        &self,
        _body: &Self::Shape,
        _copies: &[(&Self::Shape, Option<&Self::Shape>)],
    ) -> Result<Vec<Option<Self::Shape>>, KernelError> {
        Err(KernelError::Unsupported("copies standing on a body"))
    }

    /// `body`, after the copies `tools` of the material features removed
    /// and added were cut from it and joined to it, with the pieces of one
    /// face of the copies joined into one face again (mitcad#5153): a face
    /// the features made that lies partly in the material they added and
    /// partly in the material they removed (a rounding at a wall's foot
    /// that runs over a face of the body before them) comes back from the
    /// cut and the join as two faces on copies of one surface. Only faces
    /// whose names are pieces of a name the tools' faces hold more than
    /// once, on B-spline surfaces, that meet along an edge on one surface
    /// are joined, named as the whole face. None when there is nothing to
    /// join or the joined faces would not be valid.
    fn join_copied_pieces(
        &self,
        _body: &Self::Shape,
        _tools: &[&Self::Shape],
    ) -> Result<Option<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("pieces of copied faces"))
    }

    // Face boxes (the `.f3d` import's face lookups through a point,
    // mitcad#119).

    /// A box (minimum and maximum corner, mm) that holds each face of the
    /// shape, in the order of [`Kernel::faces`]: a point farther than a
    /// distance from a face's box is farther from the face. A face may get
    /// an unbounded box.
    fn face_boxes(&self, _shape: &Self::Shape) -> Result<Vec<[Vec3; 2]>, KernelError> {
        Err(KernelError::Unsupported("face boxes"))
    }

    // Base features that adopt the shapes their data was written from
    // (mitcad#244).

    /// The body [`Kernel::import_brep`] reads from `shape`'s B-rep data
    /// ([`Kernel::brep_data`]), made of `shape` itself without writing and
    /// reading the data: the same faces in the same order, face i named
    /// `<feature>:import(<first_face + i>)`, and its number of faces. It
    /// may share `shape`'s sub-shapes and keep what was measured of it that
    /// does not depend on face names.
    fn adopt_shape(
        &self,
        _feature: FeatureUid,
        _shape: &Self::Shape,
        _first_face: u32,
    ) -> Result<(Self::Shape, u32), KernelError> {
        Err(KernelError::Unsupported("adopted bodies"))
    }

    // Tangent chains (the application's hover of Fillet, Chamfer and the
    // face tools, mitcad#290).

    /// The tangent chains of the shape: with `faces` false the groups of
    /// two or more named edges that a fillet or chamfer with a tangent
    /// chain rounds together when one of them is selected (the edges that
    /// meet end to end in the same direction, within 0.01 rad, between
    /// faces at an angle); with `faces` the groups of faces connected
    /// through smooth edges, which a shell, draft, replace face or offset
    /// face with a tangent chain takes together (each face by its first name). Every
    /// edge or face is in at most one group; one in none stands alone.
    fn tangent_chains(
        &self,
        _shape: &Self::Shape,
        _faces: bool,
    ) -> Result<Vec<Vec<String>>, KernelError> {
        Err(KernelError::Unsupported("tangent chains"))
    }

    // Bodies from their boundaries and from triangles (the IFC import's
    // breps and face sets, mitcad#273; the inputs in `crate::boundary`).

    /// The body a boundary bounds: a solid of each closed shell, a sheet
    /// body of the others; faces that do not build are left out and
    /// reported (an error when none builds).
    fn boundary_body(
        &self,
        _body: &crate::boundary::BoundaryBody,
    ) -> Result<(Self::Shape, crate::boundary::BoundaryReport), KernelError> {
        Err(KernelError::Unsupported("bodies from boundaries"))
    }

    /// A mesh body of triangles (indices into `points`, counter-clockwise
    /// seen from outside), as an STL file gives one.
    fn triangle_body(
        &self,
        _points: &[[f64; 3]],
        _triangles: &[[u32; 3]],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("mesh bodies from triangles"))
    }

    // Contacts of a new Extrude's tool: the operation it chooses until the
    // user picks one (mitcad#289).

    /// How the tool lies against each body ([`ToolContact`]), with the
    /// contact test of Join. Cheap enough to follow a dragged distance: the
    /// caller leaves out bodies whose boxes the tool's does not reach.
    /// Extrude's automatic operation asks it of the whole tool for Join,
    /// and of the tool's start (the extrusion a small step long from where
    /// each side begins) for Cut: an extrusion goes into a body when it
    /// starts inside it (mitcad#4284).
    fn tool_contacts(
        &self,
        _tool: &Self::Shape,
        _bodies: &[&Self::Shape],
    ) -> Result<Vec<ToolContact>, KernelError> {
        Err(KernelError::Unsupported("tool contacts"))
    }

    // The volume a change makes, from the faces it changed (the `.ipt`
    // import's check of an item's change, mitcad#235).

    /// The volume an operation added (negative: removed) as its changed
    /// faces bound it, mm³: the faces of `after` that `before` does not
    /// have (as [`Kernel::new_faces`] tells them) less those of `before`
    /// that `after` does not have, integrated about one point. The faces
    /// both have cancel exactly, so a large face the change left alone
    /// adds none of its integration's noise. Also how uncertain that is
    /// from the changed faces' edges: a third of each edge's length times
    /// its tolerance beyond 1e-7 mm times its distance from the point
    /// (stored faces trimmed by approximated curves, mitcad#235).
    fn changed_volume(
        &self,
        _before: &[&Self::Shape],
        _after: &[&Self::Shape],
    ) -> Result<(f64, f64), KernelError> {
        Err(KernelError::Unsupported("changed volume"))
    }

    // Joins within a tolerance (an importer's bodies that match a file's
    // only within its geometric tolerance, mitcad#298).

    /// [`Kernel::boolean`]'s join, widened where it fails exactly: a tool
    /// that touches no target still joins the targets within `tolerance`
    /// mm of it, a tool solid the exact join leaves on its own beside a
    /// target within it is merged, and a join whose result is invalid or
    /// keeps a planar face of the tool and a target's on each other (within
    /// 1e-5 mm, mitcad#5072) is retried; each with the smallest fuzzy
    /// value that works, up to
    /// `tolerance`. A join that works exactly is the same as `boolean`'s.
    fn join_within(
        &self,
        _targets: &[&Self::Shape],
        _tool: &Self::Shape,
        _tolerance: f64,
    ) -> Result<BooleanOutput<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("joins within a tolerance"))
    }

    // Cuts within a tolerance (an importer's bodies that match a file's
    // only within its geometric tolerance, mitcad#235).

    /// [`Kernel::boolean`]'s cut, widened where it fails exactly: a cut of
    /// a target that gives an error, an invalid result, a result whose
    /// solids could not be built with all the faces or one with pieces of
    /// the tool left inside it is retried with the
    /// smallest fuzzy value up to `tolerance` that gives a valid result of
    /// all its faces. A cut that works exactly is the same as `boolean`'s.
    fn cut_within(
        &self,
        _targets: &[&Self::Shape],
        _tool: &Self::Shape,
        _tolerance: f64,
    ) -> Result<BooleanOutput<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("cuts within a tolerance"))
    }

    // Several bodies cut at once (mitcad#8151).

    /// [`Kernel::boolean`]'s cut of several targets, each a body of its own,
    /// which the kernel works on beside each other: every piece has one
    /// source. Where the cut of any of them fails, the whole call does; the
    /// caller learns which by cutting them one by one, as it does with a
    /// kernel without this.
    fn cut_at_once(
        &self,
        _targets: &[&Self::Shape],
        _tool: &Self::Shape,
    ) -> Result<BooleanOutput<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("cuts of several bodies at once"))
    }

    // BUILD: the face names of derived parts (mitcad#375).

    /// The shape with its faces renamed, its geometry shared: a face name
    /// listed in `renames` takes the name it is paired with; every other
    /// name `n` becomes `<prefix>(n)` (a prefix such as `F7:part`), or stays
    /// when `prefix` is empty. Names are matched whole, `#k` included.
    fn rename_faces(
        &self,
        _shape: &Self::Shape,
        _prefix: &str,
        _renames: &[(FaceName, FaceName)],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("renaming faces"))
    }

    // Section curves of sketches (mitcad#389).

    /// Where `plane` cuts the faces `face` resolves to (every face of a name
    /// without `#k`; all of the shape's faces when None), in model space:
    /// a curve per piece, except that B-spline pieces which meet end to end
    /// where no other piece ends (a thread's flanks cut along its axis)
    /// become one B-spline, exactly. Each with the faces its pieces lie on.
    /// Empty when the plane misses them.
    fn section_curves(
        &self,
        _shape: &Self::Shape,
        _face: Option<&FaceName>,
        _plane: &DatumPlane,
    ) -> Result<Vec<SectionCurve>, KernelError> {
        Err(KernelError::Unsupported("section curves"))
    }

    // Unions within a tolerance (an importer's bodies whose faces lie on
    // each other only within its geometric tolerance, mitcad#397).

    /// [`Kernel::unite`], widened where it fails exactly: a union whose
    /// result is invalid is retried with the smallest fuzzy value up to
    /// `tolerance` mm that gives a valid one. A union that works exactly is
    /// the same as `unite`'s.
    fn unite_within(
        &self,
        _shapes: &[&Self::Shape],
        _tolerance: f64,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("unions within a tolerance"))
    }

    // Section Analysis of many bodies at once (mitcad#438). The defaults
    // take one after another; the OCCT kernel works them out on all cores.

    /// [`Kernel::section`] of each shape at its plane, in order.
    fn section_all(
        &self,
        items: &[(&Self::Shape, DatumPlane)],
    ) -> Vec<Result<Section<Self::Shape>, KernelError>> {
        items
            .iter()
            .map(|(shape, plane)| self.section(shape, plane))
            .collect()
    }

    /// [`Kernel::clip`] of each shape at its plane, in order.
    fn clip_all(
        &self,
        items: &[(&Self::Shape, DatumPlane)],
    ) -> Vec<Result<Self::Shape, KernelError>> {
        items
            .iter()
            .map(|(shape, plane)| self.clip(shape, plane))
            .collect()
    }

    // Contact sets: bodies that stop each other while joints move
    // (mitcad#454; `mitcad_model::contact`).

    /// For each pair of bodies, each placed by its rigid transform, the
    /// volume (mm³) where they pass through each other: 0 when they are
    /// apart or only touch (faces within `tolerance`, mm, of each other
    /// count as touching). The caller leaves out pairs whose boxes are
    /// apart; the kernel may work the pairs out at once.
    fn overlap_volumes(
        &self,
        _pairs: &[PlacedPair<'_, Self::Shape>],
        _tolerance: f64,
    ) -> Result<Vec<f64>, KernelError> {
        Err(KernelError::Unsupported("contact between moving bodies"))
    }

    // Emboss: profiles wrapped onto cylinders (mitcad#458; the planar
    // emboss is an extrusion).

    /// The tool of an emboss on a cylindrical face (see [`EmbossWrapSpec`]).
    fn wrapped_emboss(&self, _spec: &EmbossWrapSpec<'_>) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("profiles wrapped onto cylinders"))
    }

    // Thin extrusions along sketch curves (mitcad#463).

    /// [`Kernel::extrude_feature`] of a thin extrusion whose walls follow
    /// chains of sketch curves instead of the boundaries of regions
    /// (`spec.regions` is empty; both sides have a wall). Each chain holds
    /// its curves in order, each running along it, and is open or closed.
    /// A closed chain's side 1 lies outside the area it encloses and side 2
    /// inside, as a region's; an open chain's side 1 lies to its right as
    /// it runs (the sketch normal up) and side 2 to its left, and its ends
    /// are square to it. Faces: `outer(<curve>)` (side 1) and
    /// `inner(<curve>)` (side 2) along each curve, `tip0(<curve>)` and
    /// `tip1(<curve>)` at an open chain's start (on its first curve) and
    /// end (its last), and the caps as an extrusion's, keyed by the
    /// chain's curves (`start(r{c1,c2})`). Walls that meet or cross make
    /// one solid.
    fn extrude_curves(
        &self,
        _spec: &ExtrudeFeatureSpec<'_, Self::Shape>,
        _chains: &[Vec<crate::sweeps::PathCurve>],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported(
            "thin extrusions along sketch curves",
        ))
    }

    // Boundary Fill: solids of the cells tool bodies enclose (mitcad#457;
    // `features/boundary_fill.rs`).

    /// The cell each point picks among the tools: all of the space inside
    /// every tool that holds the point and outside every other tool (one
    /// shape, of several solids where that space falls apart), in the
    /// order of the points. The cells come from one division of space by
    /// all the tools' faces, so cells that meet share their faces; each
    /// face keeps the names of the tool faces it is a piece of. A point
    /// that no tool holds, or that lies on a tool's boundary, is an error.
    /// The tools are not changed.
    fn boundary_cells(
        &self,
        _tools: &[&Self::Shape],
        _points: &[Vec3],
    ) -> Result<Vec<BoundaryCell<Self::Shape>>, KernelError> {
        Err(KernelError::Unsupported("boundary fill"))
    }

    /// Boundary Fill with surface bodies and planes among the tools
    /// (mitcad#2149): the closed regions that the faces of all the tools
    /// and the planes bound together (the faces divide space once; a
    /// region is a part of space that they close off all round, faces
    /// that close nothing off left out). A plane is cut to a square that
    /// reaches past the tools, the points and the planes' crossings; its
    /// pieces are named `<feature>:plane<i>` (`i` from 1, in the order of
    /// the planes), the tools' pieces keep their names as in
    /// [`Kernel::boundary_cells`]. Every closed region comes with a point
    /// inside it, in a deterministic geometric order; each point asked
    /// about is placed in the region holding it, or on a face, or in an
    /// open region with the places of the gap it leaks through. The tools
    /// are not changed.
    fn boundary_regions(
        &self,
        _feature: FeatureUid,
        _tools: &[&Self::Shape],
        _planes: &[DatumPlane],
        _points: &[Vec3],
    ) -> Result<BoundaryRegions<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported(
            "boundary fill with surfaces and planes",
        ))
    }

    // Patch, Stitch and Thicken: surface bodies filled, sewn and made solid
    // (mitcad#456; `crate::surfaces`).

    /// One surface body per region, in the regions' order: the region's
    /// planar face `<feature>:patch(<region>)` on the sketch's plane, its
    /// normal the sketch's.
    fn patch_regions(
        &self,
        _feature: FeatureUid,
        _frame: &SketchFrame,
        _regions: &[ProfileRegion],
    ) -> Result<Vec<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("patches of sketch regions"))
    }

    /// The loops of the body's free edges (edges of one face only: the open
    /// boundaries of a surface body), in a deterministic geometric order.
    fn open_boundaries(
        &self,
        _shape: &Self::Shape,
    ) -> Result<Vec<crate::surfaces::OpenBoundary>, KernelError> {
        Err(KernelError::Unsupported("open boundaries"))
    }

    /// A surface body of one face, `<feature>:patch`, filling a closed loop
    /// of the body's edges ([`crate::surfaces::PatchLoopSpec`]): a plane
    /// when the loop lies in one and the patch only passes through its
    /// edges, else a surface fitted to the edges that meets the face beside
    /// each edge as its continuity asks and passes through the points. The
    /// body is not changed.
    fn patch_loop(
        &self,
        _spec: &crate::surfaces::PatchLoopSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("patches of edge loops"))
    }

    /// The shapes' faces sewn together where their edges lie within
    /// `tolerance` (mm; 0 for the kernel's own precision): one shape, a
    /// solid where the faces close up, else a surface body. The faces keep
    /// their names. Several shapes none of which is sewn to another (no
    /// open edge of one meets one of another), one of them closed (a solid,
    /// which has no open edges), are refused with
    /// [`KernelError::STITCH_NOTHING_SEWN`] (mitcad#4246); surface bodies
    /// alone that meet nowhere become one shape of their pieces.
    fn stitch(
        &self,
        _shapes: &[&Self::Shape],
        _tolerance: f64,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("stitch"))
    }

    /// A surface body made solid by a wall `thickness` thick (mm, not 0)
    /// along its faces' normals, against them when negative, or half of
    /// it to each side when `symmetric`. The faces of the wall are
    /// `<feature>:front(<face>)` on the side the face's normal points to,
    /// `<feature>:back(<face>)` on the other and `<feature>:wall(<face>)`
    /// along the face's free edges.
    fn thicken(
        &self,
        _feature: FeatureUid,
        _shape: &Self::Shape,
        _thickness: f64,
        _symmetric: bool,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("thicken"))
    }

    /// The named faces of a surface body as a surface body of their own, the
    /// others left out (mitcad#8192): they keep their names and normals, and
    /// stay joined along the edges they share. The body is not changed.
    fn faces_sheet(
        &self,
        _shape: &Self::Shape,
        _faces: &[FaceName],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("selections of a surface's faces"))
    }

    // Surface modelling, surface sweeps: Extrude, Revolve, Sweep and Loft
    // making surface bodies (mitcad#455; `crate::surface_modelling`).

    /// The shape's faces but `feature`'s faces in one of the `roles` (a
    /// sweep's caps `start`, `end` and `mid`), as a surface body: one shell
    /// per shell of the shape they were in. The faces keep their names.
    fn open_faces(
        &self,
        _shape: &Self::Shape,
        _feature: FeatureUid,
        _roles: &[&str],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("surface sweeps"))
    }

    /// A surface body swept straight from chains of curves (each in order,
    /// running along it; open or closed; `features::path::wall_chains`):
    /// from the start, side one's
    /// distance along `spec.direction` and side two's against it. The
    /// start is the profile plane moved along the sketch normal; ends at
    /// targets and tapers are not taken (a taper:
    /// [`Self::extrude_leaning_sheet`]), the regions are not used. Faces
    /// `<feature>:side(<curve>)`.
    fn extrude_sheet(
        &self,
        _spec: &ExtrudeFeatureSpec<'_, Self::Shape>,
        _chains: &[Vec<crate::sweeps::PathCurve>],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("surface extrusions of curves"))
    }

    /// [`Self::extrude_sheet`] with leaning walls (mitcad#6980): at the
    /// distance `t` along a side the curves lie moved sideways by
    /// `t tan(taper)` in the plane across `lean.view`, each chain to the
    /// side `lean.left` gives it; a side's distance may be negative as the
    /// solid's ([`SideEnd::Distance`]). Lines give planes, arcs in a plane
    /// across the direction cones, other curves surfaces ruled to their
    /// offsets. A wall that two sides bend is two pieces (`#0`, `#1`).
    /// Fails in words where a wall folds, the walls cross each other or a
    /// corner cannot be made ([`KernelError::SHEET_TAPER_FOLDS`] and those
    /// after it).
    fn extrude_leaning_sheet(
        &self,
        _spec: &ExtrudeFeatureSpec<'_, Self::Shape>,
        _chains: &[Vec<crate::sweeps::PathCurve>],
        _lean: &SheetLean,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported(
            "a taper on a surface extrusion of curves",
        ))
    }

    /// A surface body turned from chains of curves about `spec.axis`, by
    /// `angle1` and `angle2` the other way; no target, the regions are not
    /// used. Faces `<feature>:side(<curve>)`.
    fn revolve_sheet(
        &self,
        _spec: &RevolveSpec<'_, Self::Shape>,
        _chains: &[Vec<crate::sweeps::PathCurve>],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("surface revolutions of curves"))
    }

    /// A surface body swept from chains of curves along `spec.path`, with
    /// its extents, orientation, end scale, twist, taper and guide rails, or
    /// along guide `surfaces` when there are some (`spec.guide` is None
    /// then), by the solid sweep's laws (mitcad#6975), or with its fixed
    /// binormal (mitcad#6994), which takes none of the end scale, twist,
    /// taper, guide rails or surfaces; the regions and the frame along the
    /// path are not used. A closed chain has the walls the same profile's
    /// sweep has. An open chain's taper moves it out square to itself by
    /// `s tan(taper)` at distance `s`, away from the area between it and the
    /// line that joins its ends, or from the path where it bounds none; round
    /// a corner of the path it is refused. Faces `<feature>:side(<curve>)`.
    fn sweep_sheet(
        &self,
        _spec: &SweepSpec<'_>,
        _chains: &[Vec<crate::sweeps::PathCurve>],
        _surfaces: &[crate::sweeps::GuideSurface<'_, Self::Shape>],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("surface sweeps of curves"))
    }

    /// A surface body lofted through sections in order, each one chain of
    /// curves (all open or all closed), smooth or `ruled`; `closed` runs
    /// from the last section back to the first. Faces
    /// `<feature>:side(<curve>)` after the first section's curves.
    /// `merge_tangent_edges` (Tangent Edges: Merge, mitcad#2162): each
    /// chain's runs of tangent curves joined first, as
    /// [`crate::sweeps::LoftSpec::merge_tangent_edges`].
    fn loft_sheet(
        &self,
        _feature: FeatureUid,
        _sections: &[Vec<crate::sweeps::PathCurve>],
        _ruled: bool,
        _closed: bool,
        _merge_tangent_edges: bool,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("surface lofts of curves"))
    }

    // Surface modelling: Offset Surface, Ruled Surface and Extend
    // (mitcad#455; `crate::surface_modelling`).

    /// A new surface body of the faces (every face when empty; with
    /// `chain` also the faces joined to them through smooth edges) copied
    /// `distance` along their normals (the faces' orientations applied;
    /// against them when negative; 0 copies them). Faces
    /// `<feature>:offset(<face>)`. The body is not changed.
    fn offset_surface(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _faces: &[FaceName],
        _distance: f64,
        _chain: bool,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("offset surfaces"))
    }

    /// A new surface body: a ruled strip off a chain of the body's edges
    /// ([`crate::surface_modelling::RuledSpec`]), a face
    /// `<feature>:ruled(<edge>)` per edge and `<feature>:corner(<vertex>)`
    /// for a round corner. The body is not changed.
    fn ruled_surface(
        &self,
        _spec: &crate::surface_modelling::RuledSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("ruled surfaces"))
    }

    /// The body with the faces along the edges (free edges of a surface
    /// body, named or of openings, each on a side of its face's parameter
    /// range) extended `distance` past them: the surface continued, or
    /// tangent or curved as it is across the edge. A negative `distance`
    /// sets the boundary back instead (mitcad#3666): a strip as wide taken
    /// off along the edges, measured along the face's own surface (`mode`
    /// does not matter). The extended faces keep their names.
    fn extend_surface(
        &self,
        _body: &Self::Shape,
        _edges: &[EdgeName],
        _openings: &[crate::surface_modelling::OpeningEdges<'_>],
        _distance: f64,
        _mode: crate::surface_modelling::ExtendMode,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("surface extensions"))
    }

    // Surface modelling: Trim, Untrim, Unstitch and Reverse Normal
    // (mitcad#455; `crate::surface_modelling`).

    /// The surface body cut by the tool
    /// ([`crate::surface_modelling::TrimSpec`]) and only the pieces kept
    /// that the keep points pick (the piece nearest each; pieces are what
    /// hangs together once cut). The faces keep their names (`#k` for
    /// pieces).
    fn trim_surface(
        &self,
        _spec: &crate::surface_modelling::TrimSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("trimmed surfaces"))
    }

    /// A face restored towards its surface: without its holes (`holes`)
    /// and with its outer boundary the surface's own bounds (`outer`; a
    /// surface without bounds: the face's span). With `in_place` the body
    /// with the face replaced (its name kept), else a new surface body of
    /// one face `<feature>:untrim(<face>)`.
    fn untrim_surface(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _face: &FaceName,
        _holes: bool,
        _outer: bool,
        _in_place: bool,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("untrimmed surfaces"))
    }

    /// The body taken apart: what is left once the named faces are taken
    /// out (None when nothing is), then each named face as a surface body
    /// of its own, in the order named. The faces keep their names.
    fn unstitch(
        &self,
        _body: &Self::Shape,
        _faces: &[FaceName],
    ) -> Result<Unstitched<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("unstitch"))
    }

    /// The body with the faces (every face when none is named) turned
    /// over; names kept.
    fn reverse_faces(
        &self,
        _body: &Self::Shape,
        _faces: &[FaceName],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("reversed faces"))
    }

    // Surface modelling: Blend Surface, Boundary Surface, Match Surface and
    // Fair Surface (mitcad#455; `crate::surface_modelling`).

    /// A new surface body of one face `<feature>:blend` bridging the two
    /// chains of edges ([`crate::surface_modelling::BlendSpec`]): each end
    /// leaves its chain repeating the face beside it up to its continuity.
    /// The bodies are not changed.
    fn blend_surface(
        &self,
        _spec: &crate::surface_modelling::BlendSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("blend surfaces"))
    }

    /// A new surface body of one face `<feature>:boundary` through the
    /// curves ([`crate::surface_modelling::BoundarySpec`]). The bodies of
    /// edge curves are not changed.
    fn boundary_surface(
        &self,
        _spec: &crate::surface_modelling::BoundarySpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("boundary surfaces"))
    }

    /// The surface body with its face (its only face when none is named;
    /// one bounded by its surface's parameter range alone) rebuilt: the
    /// side of the face nearest the chain of the target's edges moved onto
    /// that chain, meeting the target's face beside it with `continuity`,
    /// the opposite side kept. The face keeps its name; the body's faces
    /// are sewn again.
    fn match_surface(
        &self,
        _body: &Self::Shape,
        _face: Option<&FaceName>,
        _target: &crate::surface_modelling::BodyEdges<'_, Self::Shape>,
        _continuity: crate::surfaces::PatchContinuity,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("matched surfaces"))
    }

    /// The body with its B-spline faces among `faces` (every face when
    /// none is named) faired ([`crate::surface_modelling::Fairing`]): their
    /// inner control points moved to smooth the faces, their boundaries
    /// kept. Faces of other surface types stay as they are; the faces keep
    /// their names.
    fn fair_surface(
        &self,
        _body: &Self::Shape,
        _faces: &[FaceName],
        _fairing: crate::surface_modelling::Fairing,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("faired surfaces"))
    }
    // Plastic part features: the band of a lip or a groove (mitcad#459;
    // `features::plastic`).

    /// The band along one loop of a planar rim face, swept along the
    /// face's outward normal ([`RimBandSpec`]): the tool a lip joins and a
    /// groove cuts.
    fn rim_band(&self, _spec: &RimBandSpec<'_, Self::Shape>) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("lip and groove bands"))
    }

    // Drawings: views with hidden lines removed and round holes
    // (mitcad#471; `mitcad_model::drawing`).

    /// The edges of the shapes seen along the view, with hidden lines
    /// removed (see [`crate::drawing_view::ViewSpec`]); a section view's cut
    /// faces as loops. The shapes are not changed.
    fn project_view(
        &self,
        _shapes: &[&Self::Shape],
        _spec: &crate::drawing_view::ViewSpec,
    ) -> Result<crate::drawing_view::ViewProjection, KernelError> {
        Err(KernelError::Unsupported("drawing views"))
    }

    /// The round holes of a solid body ([`crate::drawing_view::RoundHole`]), in a
    /// deterministic geometric order; none for other bodies.
    fn round_holes(
        &self,
        _shape: &Self::Shape,
    ) -> Result<Vec<crate::drawing_view::RoundHole>, KernelError> {
        Err(KernelError::Unsupported("round holes"))
    }

    // Gears: toothed profiles swept along their axis or ruled to an apex
    // (mitcad#472; `features::gear`).

    /// A gear's profile swept along its axis ([`GearSweepSpec`]): straight,
    /// turned about the axis (helical teeth) or moved across it (a helical
    /// rack's), in steps.
    fn gear_sweep(&self, _spec: &GearSweepSpec<'_>) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("gears"))
    }

    /// A straight bevel gear's teeth ruled to its apex and trimmed by its
    /// blank ([`GearConeSpec`]).
    fn gear_cone(&self, _spec: &GearConeSpec<'_>) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("bevel gears"))
    }

    /// A crown gear's tooth lofted through its planar sections
    /// ([`GearLoftSpec`], mitcad#2607).
    fn gear_loft(&self, _spec: &GearLoftSpec<'_>) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("crown gears"))
    }

    // Sketch text shaped by the model (mitcad#473; `sketch::fonts`).

    /// The file of an installed font family and style ([`FontSource`]),
    /// which the model reads to shape a text that needs it (right-to-left
    /// or joined scripts). An error when the family is not installed.
    fn font_source(&self, _request: &FontRequest<'_>) -> Result<FontSource, KernelError> {
        Err(KernelError::Unsupported("font files of installed fonts"))
    }

    /// A conical face ([`ConeFace`]): sketch profiles wrap onto it by its
    /// development (`EmbossWrapSpec::half_angle`).
    fn face_cone(&self, _shape: &Self::Shape, _face: &FaceName) -> Result<ConeFace, KernelError> {
        Err(KernelError::Unsupported("face cones"))
    }

    // Faces moved by a rigid motion (mitcad#343).

    /// Moves the faces by the rigid `motion`, each keeping its surface,
    /// moved; their neighbours stay on their surfaces and extend or shorten
    /// up to them. Every face keeps its names; a motion that would change
    /// the body's faces is an error.
    fn move_faces(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _faces: &[FaceName],
        _motion: &Transform,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("move faces"))
    }

    // Section Analysis off the UI thread (mitcad#438).

    /// What another thread may read of each shape, at its plane, while this
    /// thread goes on using the shapes (the view meshes them, a model job
    /// meshes shapes that share their faces): `Some(copy)`, sharing no
    /// sub-shape with the shape (the same face names), for a shape the
    /// plane may cut or touch; `None` for one the plane passes farther than
    /// its tolerances, whose [`Kernel::clip`] keeps or removes it whole and
    /// whose [`Kernel::section`] is empty, told from what the shape keeps
    /// of itself (its box, measured now) without reading its sub-shapes.
    /// Run on the thread that owns the shapes. The default copies nothing
    /// (a kernel whose shapes share nothing): every shape as it is.
    fn detach_all(
        &self,
        items: &[(&Self::Shape, DatumPlane)],
    ) -> Vec<Result<Option<Self::Shape>, KernelError>> {
        items
            .iter()
            .map(|(shape, _)| Ok(Some((*shape).clone())))
            .collect()
    }

    // An export on another thread (Export on Save, mitcad#7241).

    /// Copies of the shapes that share no sub-shape with them, which another
    /// thread reads and meshes while this one goes on using the shapes; what
    /// the shapes share among themselves their copies share alike, so that a
    /// file written from the copies is the one written from the shapes. Run
    /// on the thread that owns the shapes. The default copies nothing (a
    /// kernel whose shapes share nothing).
    fn independent_copies(&self, shapes: &[&Self::Shape]) -> Result<Vec<Self::Shape>, KernelError> {
        Ok(shapes.iter().map(|shape| (*shape).clone()).collect())
    }

    // Extrusions of a planar body face (mitcad#535; `features::extrude`).

    /// A planar face of a body swept as an extrusion's profile (see
    /// [`FaceExtrudeSpec`]); the body is left as it is. A face that is not
    /// planar, has no surface (a mesh body's) or is not one face is an
    /// error.
    fn extrude_face(
        &self,
        _spec: &FaceExtrudeSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("extrusions of body faces"))
    }

    // Revolutions of a planar body face (mitcad#539; `features::revolve`).

    /// A planar face of a body turned as a revolution's profile (see
    /// [`FaceRevolveSpec`]); the body is left as it is. A face that is not
    /// planar, has no surface (a mesh body's), is not one face, crosses
    /// the axis or has the axis through it is an error.
    fn revolve_face(
        &self,
        _spec: &FaceRevolveSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("revolutions of body faces"))
    }

    // Sweeps of a planar body face (mitcad#543; `features::sweep`).

    /// A planar face of a body swept along a path as a sweep's profile:
    /// `spec` without regions (its frame unused: the face's plane is the
    /// profile's), the face as [`crate::sweeps::ProfileFace`] gives it; the
    /// body is left as it is. Faces are named as a sweep's: `side(<edge>)`
    /// by the edge's name in the body (an edge without one by its index
    /// among the face's edges), the caps `start(<key>)` and `end(<key>)`. A
    /// face that is not planar, has no surface or is not one face is an
    /// error.
    fn face_sweep(
        &self,
        _spec: &SweepSpec<'_>,
        _face: &crate::sweeps::ProfileFace<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("sweeps of body faces"))
    }

    // The lumps of a body cut lump by lump (mitcad#658; `features::base`).

    /// How many solids the shape holds, without making a shape of each
    /// ([`Kernel::solids`] names every face of each).
    fn solid_count(&self, _shape: &Self::Shape) -> Result<usize, KernelError> {
        Err(KernelError::Unsupported("solid counts"))
    }

    // Boxes of single faces and edges (the `faces` and `edges` queries'
    // geometry, mitcad#714).

    /// The tight axis-aligned box of each face at these indices of the
    /// shape's face order ([`Kernel::faces`]), as [`Kernel::bounding_box`]
    /// measures a body; None for a face without geometry.
    fn face_bounding_boxes(
        &self,
        _shape: &Self::Shape,
        _faces: &[usize],
    ) -> Result<Vec<Option<BoundingBox>>, KernelError> {
        Err(KernelError::Unsupported("face bounding boxes"))
    }

    /// The same of the edges at these indices of [`Kernel::edges`]' order;
    /// None for a degenerate edge.
    fn edge_bounding_boxes(
        &self,
        _shape: &Self::Shape,
        _edges: &[usize],
    ) -> Result<Vec<Option<BoundingBox>>, KernelError> {
        Err(KernelError::Unsupported("edge bounding boxes"))
    }

    // The extended tool of a split or trim, for its preview (mitcad#712;
    // `features::face_refs::extended_tools`).

    /// The faces [`Kernel::split_body`], [`Kernel::split_faces`] and
    /// [`Kernel::trim_surface`] cut with when their targets lie in
    /// `bounds`: a plane as a face across the box, a face grown along its
    /// surface with `extend` (as those operations grow it, the same
    /// construction), a body's faces, sketch curves swept through the box;
    /// clipped to `bounds`. The tool's shapes are left as they are; an
    /// error when nothing of the tool lies in the box.
    fn extended_tool(
        &self,
        _tool: &ToolInput<'_, Self::Shape>,
        _extend: bool,
        _bounds: &BoundingBox,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("extended tools"))
    }

    // Crossing points of a sketch's Intersect (mitcad#736; `sketch/project.rs`).

    /// Where `plane` crosses the edges `edge` resolves to (every edge of a
    /// name without `#k`), in model space, each point once: a point where
    /// an edge passes through the plane or touches it, and the ends of an
    /// edge (or of a piece of it) that lies in the plane. Empty when the
    /// plane misses them.
    fn section_points(
        &self,
        _shape: &Self::Shape,
        _edge: &EdgeName,
        _plane: &DatumPlane,
    ) -> Result<Vec<[f64; 3]>, KernelError> {
        Err(KernelError::Unsupported("section points"))
    }

    // Features evaluated on worker threads (the recompute, mitcad#842).

    /// Runs `f`, the work of a thread that evaluates features on a fork of
    /// this kernel ([`Kernel::fork`]) beside the recompute's own thread:
    /// the kernel sets the thread up as it does the threads it computes on
    /// (the OCCT kernel: its crash handlers). Kernels that need nothing
    /// just run `f`.
    fn worker_thread<R>(&self, f: impl FnOnce() -> R) -> R {
        f()
    }

    // Warm opens from the result store (mitcad#858): display meshes kept
    // with the bodies, and stored shapes unpacked when something reads them.

    /// The display triangulations the application's view meshing left in
    /// the shape (a shape meshed for display to the end), as bytes for
    /// [`Kernel::restore_display_mesh`] of the same build.
    fn display_mesh_bytes(&self, _shape: &Self::Shape) -> Result<Vec<u8>, KernelError> {
        Err(KernelError::Unsupported("storing display meshes"))
    }

    /// Gives the shape the display triangulations of
    /// [`Kernel::display_mesh_bytes`] of the same body's shape, and marks it
    /// meshed for display; how many faces were given one (0 when the shape
    /// was meshed already). Bytes of another shape write nothing: an error.
    fn restore_display_mesh(
        &self,
        _shape: &Self::Shape,
        _bytes: &[u8],
    ) -> Result<usize, KernelError> {
        Err(KernelError::Unsupported("restoring display meshes"))
    }

    /// How a stored shape ([`Kernel::shape_bytes`]) is made later, without
    /// the kernel at hand, and what stands in a recompute's body states
    /// for one not made yet (the result store's lazy restore,
    /// `crate::store` in the model). Unsupported: stored results are read
    /// whole.
    fn shape_unpacker(&self) -> Result<ShapeUnpacker<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("unpacking stored shapes later"))
    }

    // Feature inputs drawn where they were (mitcad#957): a Fillet's or a
    // Chamfer's picked edges as polylines, kept with its result.

    /// The edges `edges` names (every edge a name resolves to) and the
    /// edges bounding the faces `faces` names, each edge once, as polylines
    /// in the shape's coordinates: points along each edge's curve, its ends
    /// included, no farther than `deflection` (mm) from it and turning by at
    /// most `angle` (radians) from one piece to the next. A degenerate edge
    /// is left out; a name the shape lacks is an error. The shape is left as
    /// it is.
    fn edge_polylines(
        &self,
        _shape: &Self::Shape,
        _edges: &[EdgeName],
        _faces: &[FaceName],
        _deflection: f64,
        _angle: f64,
    ) -> Result<Vec<Vec<[f64; 3]>>, KernelError> {
        Err(KernelError::Unsupported("edge polylines"))
    }

    // Dogbones: relief cuts at a body's inside corners for a router bit
    // (mitcad#1011; `features::dogbone`).

    /// The reliefs of a dogbone ([`DogboneSpec`]) as one tool shape, a
    /// cylinder of the tool's diameter along each inside corner edge it
    /// takes, placed so that the tool reaches the sharp corner: the tool a
    /// dogbone cuts from the body. The body is left as it is. A picked edge
    /// that is not straight or not an inside (concave) corner is an error
    /// that says so; picks that hold no such edge are an error too.
    fn dogbone_tool(
        &self,
        _spec: &DogboneSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("dogbones"))
    }

    // Emboss by projection: profiles projected onto any face (mitcad#1091;
    // `features::emboss`).

    /// The tool of an emboss whose profiles are projected onto a face
    /// ([`EmbossProjectSpec`]) and raised from it or sunk into it along the
    /// face's normals. The body is left as it is. A profile whose
    /// projection falls partly or wholly off the face is an error that
    /// names it.
    fn projected_emboss(
        &self,
        _spec: &EmbossProjectSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("profiles projected onto faces"))
    }

    // Topology counts for Physical Properties (mitcad#1095).

    /// How many distinct faces, edges and vertices the shape has (an edge
    /// two faces share counts once, a seam edge once). A mesh body's faces
    /// have no surfaces: callers leave its counts out.
    fn topology_counts(&self, _shape: &Self::Shape) -> Result<TopologyCounts, KernelError> {
        Err(KernelError::Unsupported("topology counts"))
    }

    // Model information (mitcad#1106).

    /// What is worth knowing of how the geometry built a shape but needs
    /// no action (a fillet made 0.1 % smaller than asked, as its exact size
    /// takes a face away that the geometry kernel cannot); the feature
    /// shows them as information, in its details, not as warnings. None
    /// for most shapes.
    fn infos(&self, _shape: &Self::Shape) -> Vec<String> {
        Vec::new()
    }

    // Outlines of faces seen along a direction: Project of a curved face
    // (mitcad#1265; `sketch/project.rs`).

    /// The faces `face` resolves to as they are seen along `direction` (a
    /// unit vector: a sketch's normal in the shape's coordinates), in model
    /// space: their boundary edges as [`Kernel::curves_of`] lists them, but
    /// without a seam edge that is not on the outline (where the face's
    /// normal is not at right angles to `direction` all along it, or the
    /// seam is seen end on: a seam is no edge of the face to see), and the
    /// face's silhouettes, the curves along which its normal is at right
    /// angles to `direction`, each clipped to the face. A cylinder's or a
    /// cone's are the generator lines where it turns away from the view (none
    /// seen along its axis), other curved surfaces' their outline curves; a
    /// plane has none. Empty when the shape has nothing by that name. The
    /// shape is left as it is.
    fn face_outline(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
        _direction: [f64; 3],
    ) -> Result<Vec<Curve3>, KernelError> {
        Err(KernelError::Unsupported("face outlines"))
    }

    // The outline of a whole body: Project of a body (mitcad#8213;
    // `sketch.project` without a source).

    /// The boundary of what the body covers seen along `direction` (a unit
    /// vector: a sketch's normal in the shape's coordinates), in model
    /// space, in a plane at right angles to it: closed loops, those round
    /// an opening right through the body too, without steps, blind pockets
    /// or a curve listed twice. A line or conic that the body's edges cut
    /// into pieces is one curve. An error in words when a loop does not
    /// close, and for a surface seen edge on, which covers nothing. The
    /// shape is left as it is.
    fn body_outline(
        &self,
        _shape: &Self::Shape,
        _direction: [f64; 3],
    ) -> Result<Vec<Curve3>, KernelError> {
        Err(KernelError::Unsupported("outlines of whole bodies"))
    }

    // The assembly structure of files (mitcad#1274).

    /// Reads a file once, as [`Kernel::read_file`] does, but with
    /// `keep_assembly` a STEP file whose assembly places two parts or more
    /// comes as its structure: each distinct part's bodies once, in the
    /// part's coordinates, and the instances that place parts and
    /// assemblies ([`FileRead::Assembly`](crate::exchange::FileRead)).
    /// Other files, and STEP files
    /// without such an assembly, come as bodies.
    fn read_file_structure(
        &self,
        _path: &str,
        _options: &ReadOptions,
        _keep_assembly: bool,
    ) -> Result<crate::exchange::FileRead<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("the assembly structure of files"))
    }

    /// [`Kernel::read_file_structure`] with the 3D annotations that the
    /// file has as data (mitcad#7236: STEP AP242). Other files, and a
    /// kernel that reads none, give the file without annotations.
    fn read_annotated_file(
        &self,
        path: &str,
        options: &ReadOptions,
        keep_assembly: bool,
    ) -> Result<crate::step_annotations::AnnotatedFile<Self::Shape>, KernelError> {
        self.read_file_structure(path, options, keep_assembly)
            .map(crate::step_annotations::AnnotatedFile::bare)
    }

    // Repeated parts: bodies equal up to a rigid motion (mitcad#1277;
    // `mitcad_model::document::repeated_parts`).

    /// Which bodies are copies of one another moved by a rigid motion (a
    /// rotation and a translation; a mirror image is not one): one entry
    /// per body, in order, naming the first body of its kind and the
    /// placement from that body onto it. Compared by topology counts,
    /// volume, area and principal moments, then by a frame of principal
    /// axes (several where the body has a symmetry, tried until one
    /// matches) that puts every vertex and face centroid within
    /// `tolerance` mm (beside the vertices' own tolerances) of the other's.
    /// A body that copies none, and a mesh body, is its own. The bodies
    /// are left as they are.
    fn rigid_copies(
        &self,
        _bodies: &[&Self::Shape],
        _tolerance: f64,
    ) -> Result<Vec<RigidCopy>, KernelError> {
        Err(KernelError::Unsupported("repeated parts"))
    }

    // Notice places (mitcad#1327).

    /// Where each of [`Kernel::notes`] is about, in the same order: the
    /// faces, edges and vertices of the shape by name and points in its
    /// coordinates (a fillet's corner that folds back on itself, the face
    /// it hangs past and its farthest point), without a body (the feature
    /// gives it). Empty, or shorter than the notes, where they have none.
    fn note_places(&self, _shape: &Self::Shape) -> Vec<Vec<crate::notice::NoticePlace>> {
        Vec::new()
    }

    // Intersection curves: two sketches' curves, each swept along its
    // sketch's normal, and where the swept surfaces cross (mitcad#1405;
    // `features::intersection_curve`).

    /// Where the surface the chain `first` (curves end to end in order, each
    /// running along it, as a path's) makes swept along `first_direction`
    /// crosses the surface the chain `second` makes swept along
    /// `second_direction`. Each chain is swept both ways from where it lies,
    /// far enough to pass through the other wherever it is. The crossing's
    /// pieces in model space, each once and in no particular order; a piece
    /// ends where a face of either surface ends (where two curves of a chain
    /// meet). Empty when the surfaces do not cross. Directions that are
    /// parallel either way are an error. The curves are left as they are.
    fn intersection_curves(
        &self,
        _first: &[crate::sweeps::PathCurve],
        _first_direction: [f64; 3],
        _second: &[crate::sweeps::PathCurve],
        _second_direction: [f64; 3],
    ) -> Result<Vec<Curve3>, KernelError> {
        Err(KernelError::Unsupported("intersection curves"))
    }

    // Sheet footprints: where an ordinary cut across a bend left the bend's
    // surfaces (mitcad#1628; `sheet::rederive`).

    /// The boundaries of the faces of `shape` that lie on the cylinder of
    /// `radius` about the axis of the bend chart `chart` (within
    /// `tolerance` mm), in the chart's coordinates: `u` the angle from
    /// `radial_start` towards `angular_direction` times `neutral_radius`,
    /// `v` along `axis` from `centre`. One list per face, each edge the
    /// face's own parameter curve of it mapped into the chart (an affine
    /// map of the cylinder's parameters, so no curve is sampled or
    /// approximated), in no particular order or direction.
    fn sheet_cylinder_footprint(
        &self,
        _shape: &Self::Shape,
        _chart: &crate::sheet_charts::CylinderEmbedding,
        _radius: f64,
        _tolerance: f64,
    ) -> Result<Vec<Vec<crate::sheet_charts::BoundedCurve2>>, KernelError> {
        Err(KernelError::Unsupported("sheet cylinder footprints"))
    }

    // Body edges in a sketch's plane: every named edge at once (mitcad#1656;
    // `document/plane_geometry.rs`).

    /// Every named edge of the shape with its curve in model space, in the
    /// kernel's edge order: for each edge, its name and what
    /// [`Kernel::curves_of`] gives for that name, read without resolving the
    /// name back. An edge whose name gives no single curve there is left
    /// out. Unsupported where the caller lists [`Kernel::edges`] and asks
    /// [`Kernel::curves_of`] each name instead.
    fn named_edge_curves(
        &self,
        _shape: &Self::Shape,
    ) -> Result<Vec<(TopoName, Curve3)>, KernelError> {
        Err(KernelError::Unsupported("named edge curves"))
    }

    // Narrow gaps between bodies that touch: their faces measured pair by
    // pair (mitcad#1672; `api/print.rs`, `print_analysis::face_gap`).

    /// Every pair of a face of `a` and a face of `b` less than `within` mm
    /// apart ([`FaceSeparation`]), the faces by index in the order of
    /// [`Kernel::faces`], in no particular order. Only faces whose boxes
    /// lie within `within` of each other are measured; each pair's
    /// distance is the exact minimum, as [`Kernel::measure_between`] gives
    /// it for the two faces.
    fn face_separations(
        &self,
        _a: &Self::Shape,
        _b: &Self::Shape,
        _within: f64,
    ) -> Result<Vec<FaceSeparation>, KernelError> {
        Err(KernelError::Unsupported("face separations"))
    }

    // Flex: flexible items routed through the model, the solids of their
    // sections that are not round, and the end ports of pipes and Flex
    // items (mitcad#1713; `crate::flex`, `features::flex`).

    /// The route of a Flex item through its nodes
    /// ([`crate::flex::FlexRouteSpec`]): its centre line, its samples with
    /// the section's orientation, and what is wrong with it. A route that
    /// passes through something or bends too tightly is no error: the
    /// best one found comes with its problems. The obstacles are left as
    /// they are.
    fn flex_route(
        &self,
        _spec: &crate::flex::FlexRouteSpec<'_, Self::Shape>,
    ) -> Result<crate::flex::FlexRoute, KernelError> {
        Err(KernelError::Unsupported("flex routes"))
    }

    /// The solid of the section swept along a route,
    /// turned as the route's samples say ([`crate::flex::FlexSolidSpec`]).
    /// A round one along a route in one plane is built as a pipe.
    fn flex_solid(
        &self,
        _spec: &crate::flex::FlexSolidSpec<'_>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("flex solids"))
    }

    /// The end port at the cap face `cap` of a pipe's or a Flex item's
    /// body (`F5:start`, `F5:end`; every piece of the name):
    /// [`crate::flex::EndPort`]. An error when the shape has no such face
    /// or the face is not planar.
    fn end_port(
        &self,
        _shape: &Self::Shape,
        _cap: &FaceName,
    ) -> Result<crate::flex::EndPort, KernelError> {
        Err(KernelError::Unsupported("end ports"))
    }

    // Curve tools: helical curves, sections of faces and bodies, and helices
    // of sketch curves (mitcad#1777; `features::helix_curve`,
    // `features::intersection_curve`, `features::helix`).

    /// A helix that moves out from its axis as it turns (see
    /// [`HelixCurveSpec`], its `growth` not zero): a curve on the cone its
    /// turns lie on, in model space, in order along it from its start, each
    /// piece running along it. A helix whose radius would reach the axis
    /// before its last turn is an error.
    fn helix_curve(&self, _spec: &HelixCurveSpec) -> Result<Vec<Curve3>, KernelError> {
        Err(KernelError::Unsupported("growing helical curves"))
    }

    /// Where the shapes of `first` together meet the shapes of `second`
    /// together ([`SectionPart`]: a whole body, or some of its faces): the
    /// section's pieces in model space, each once and in no particular
    /// order; a piece ends where a face of either side ends. Empty when they
    /// do not meet. A face name that finds no face of its shape is an
    /// error. The shapes are left as they are.
    fn shape_section(
        &self,
        _first: &[SectionPart<'_, Self::Shape>],
        _second: &[SectionPart<'_, Self::Shape>],
    ) -> Result<Vec<Curve3>, KernelError> {
        Err(KernelError::Unsupported("sections of faces and bodies"))
    }

    /// A surface body of chains of curves (each in order, running along
    /// it; open or closed; `features::path::wall_chains`) moved by the
    /// helix's screw motion ([`HelixSpec`]: its axis, pitch, revolutions,
    /// hand, and its growth and ends as MitCad's construction builds them,
    /// mitcad#1797; no seam shift; the regions and bodies are not used).
    /// Faces `<feature>:side(<curve>)`.
    fn helix_sheet(
        &self,
        _spec: &HelixSpec<'_, Self::Shape>,
        _chains: &[Vec<crate::sweeps::PathCurve>],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("helices of curves"))
    }

    // Subdivision surfaces: Form bodies sewn from the bicubic patches of a
    // control cage's limit surface (mitcad#1757; `features::form`).

    /// A body of B-spline patches ([`PatchBodySpec`]): each patch a face
    /// named by its `face` (the whole name, split suffix and all), sewn to
    /// its neighbours within `tolerance`. With `closed` the faces must close
    /// into one solid (oriented with its material inside), else it is an
    /// error; without, the sewn faces are a surface body (a sheet). The
    /// surfaces are kept as given: no face is joined with another.
    fn patch_body(&self, _spec: &PatchBodySpec<'_>) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("bodies of surface patches"))
    }

    // Fill Cavity: the empty spaces of a body below a cap plane
    // (mitcad#1818; `features::fill_cavity`).

    /// The empty spaces of the body inside the box of [`CavitySpec`]: the
    /// box less the body, one shape per solid, in a deterministic geometric
    /// order. A piece's faces keep the names of the body faces they are
    /// pieces of; the box's own faces are named after `feature`: the top
    /// (the face on the cap) `top`, the four sides `<feature>:fill_side(k)`
    /// (k 0 to 3) and the bottom `<feature>:fill_bottom`, pieces of one
    /// face numbered `#k`. A box the body does not reach is one piece, the
    /// box whole; a box the body fills has none. The body is not changed.
    fn cavity_pieces(
        &self,
        _spec: &CavitySpec<'_, Self::Shape>,
    ) -> Result<Vec<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("cavity fills"))
    }

    // Sketches on cylindrical and conical faces (mitcad#1768;
    // `crate::developed`).

    /// The curves of a sketch on a cylindrical or conical face laid onto it
    /// and ruled along its normals ([`WrappedCurvesSpec`]): a surface body
    /// of one band per curve, faces `<feature>:band(<curve>)`, which Split
    /// Face splits the face with.
    fn wrapped_curves(&self, _spec: &WrappedCurvesSpec<'_>) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("curves laid onto curved faces"))
    }

    // Press Pull continued: planar faces carried Straight or Along their
    // walls, tapered by a draft or a scale (mitcad#1850;
    // `features::press_pull`).

    /// Each face (planar; each name every face it finds) continued as a
    /// profile ([`PressPullSpec`]) and the new piece joined to the body (a
    /// positive distance) or cut from it (a negative one). Faces are named
    /// after `feature` as an extrusion of a face's: `side(<edge>)` from
    /// each edge of the face by its name in the body, `start(<face>)` on
    /// the face and `end(<face>)` the moved end, which also keeps the
    /// face's own names; `<face>` is the face's name that finds it alone.
    /// Along walls that neither turn about one axis nor run along one
    /// direction, a turn that runs into the body or comes round to the
    /// face, and a taper that closes the face are errors in words, their
    /// places painted. The body is left as it is.
    fn press_pull(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _faces: &[FaceName],
        _spec: &PressPullSpec,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported(
            "press pull straight or along the walls",
        ))
    }

    /// How the walls of a planar face continue past it ([`FaceRun`]), for
    /// Press Pull's handle and choices. A name that finds no face or
    /// several, and a face that is not planar, are errors.
    fn face_run(&self, _body: &Self::Shape, _face: &FaceName) -> Result<FaceRun, KernelError> {
        Err(KernelError::Unsupported("how a face's walls continue"))
    }

    // Mesh bodies with texture coordinates (mitcad#1862; the glTF import,
    // `exchange::gltf_import`).

    /// A mesh body as [`Kernel::triangle_body`] makes one, each point with
    /// its texture coordinates (`uvs`, one per point: u to the image's
    /// right, v up it, the image once over 0 to 1), which the body keeps
    /// for an appearance projected by them (`appearance::Projection::Uv`).
    /// Errors as `triangle_body`, and when `uvs` is not one per point.
    fn textured_triangle_body(
        &self,
        _points: &[[f64; 3]],
        _triangles: &[[u32; 3]],
        _uvs: &[[f64; 2]],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported(
            "mesh bodies with texture coordinates",
        ))
    }

    // Faces and edges stored as other types read as what they are (the
    // `faces` and `edges` queries, mitcad#1863; `api/face_lists.rs`).

    /// The surfaces of these faces (by index in the order of
    /// [`Kernel::faces`]), each as [`Kernel::face_geometry`] reads one
    /// face: a face stored as a spline, a revolution or an extrusion
    /// within 1e-6 mm of a plane, cylinder, cone, sphere or torus is that
    /// one; the others `Other` with their stored type, as
    /// [`Kernel::face_geometries`] gives them. An index out of range is an
    /// error.
    fn recognised_face_geometries(
        &self,
        _shape: &Self::Shape,
        _faces: &[usize],
    ) -> Result<Vec<SurfaceGeometry>, KernelError> {
        Err(KernelError::Unsupported("recognized face geometries"))
    }

    /// The curves of these edges (by index in the order of
    /// [`Kernel::edges`]), each as [`Kernel::edge_geometry`] reads one
    /// edge: an edge stored as a spline within 1e-6 mm of a line or a
    /// circle is that one; the others `Other` with their stored type
    /// (`degenerate` for degenerate edges).
    fn recognised_edge_geometries(
        &self,
        _shape: &Self::Shape,
        _edges: &[usize],
    ) -> Result<Vec<CurveGeometry>, KernelError> {
        Err(KernelError::Unsupported("recognized edge geometries"))
    }

    // Remarks: what the panel points out while it is open (mitcad#1914).

    /// What the geometry points out of how it built a shape that the user
    /// accepts with the result (a fillet's or a chamfer's tangent chain
    /// that stops where other sharp edges meet, the edges that continue it
    /// left sharp), each with its places as [`Kernel::note_places`] gives
    /// a note's. The feature's panel shows them as information while it
    /// is open; they are no warning and mark nothing once it is accepted.
    /// None for most shapes.
    fn remarks(&self, _shape: &Self::Shape) -> Vec<(String, Vec<crate::notice::NoticePlace>)> {
        Vec::new()
    }

    // STEP export of the component tree (mitcad#1915;
    // `mitcad_model::exchange::step_tree`).

    /// Writes a STEP file of a design's component tree
    /// ([`ExportTree`](crate::exchange::ExportTree)): `definitions[0]` as
    /// the top assembly named after the file, every other definition once,
    /// instanced by each of its instances (named after them) at their
    /// placements. A definition that holds bodies only is a part named
    /// after it (one body, or bodies that are each one solid, kept apart
    /// by name and colour); any other is an assembly whose instances come
    /// first, then a part per body (named after the body) at each of the
    /// body's placements. `options.format` is STEP; its schema and unit
    /// apply. The definitions' annotations (mitcad#7236, AP242 only) are
    /// written as data and as pictures; returns those that did not become
    /// data.
    fn write_step_tree(
        &self,
        _path: &str,
        _tree: &crate::exchange::ExportTree<'_, Self::Shape>,
        _options: &ExportOptions,
    ) -> Result<Vec<crate::step_annotations::Unwritten>, KernelError> {
        Err(KernelError::Unsupported("STEP component trees"))
    }

    // Silhouettes of curved faces on drawings' views: dimensions to a
    // curved outline and its extreme points (mitcad#1909;
    // `api/drawing_silhouettes.rs`).

    /// The silhouettes of the faces `face` resolves to seen along
    /// `direction` (a unit vector in the shape's coordinates): the curves
    /// on each face along which its normal is at right angles to
    /// `direction`, clipped to the face, in model space, as
    /// [`Kernel::face_outline`] gives them after the face's boundary edges
    /// (a cylinder's or a cone's generator lines where it turns away, other
    /// curved faces' outline curves; a plane has none). Empty when the
    /// shape has nothing by that name. The shape is left as it is.
    fn face_silhouettes(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
        _direction: [f64; 3],
    ) -> Result<Vec<Curve3>, KernelError> {
        Err(KernelError::Unsupported("face silhouettes"))
    }

    // Flex drape: a Flex item let hang, the chain its centre line hangs as
    // and the nodes that keep its shape (mitcad#1713; `crate::flex_drape`).

    /// The chain of a hanging item simulated for `spec.seconds`
    /// ([`crate::flex_drape::DrapeStepSpec`]): where its points are then,
    /// their velocities, the section's orientation, what each lies on and
    /// whether it rests. The obstacles are left as they are.
    fn flex_drape_step(
        &self,
        _spec: &crate::flex_drape::DrapeStepSpec<'_, Self::Shape>,
    ) -> Result<crate::flex_drape::DrapeStep, KernelError> {
        Err(KernelError::Unsupported("hanging flex items"))
    }

    /// The fewest points of a resting chain through which the item's route
    /// is the chain's shape within the tolerance
    /// ([`crate::flex_drape::DrapeNodesSpec`]).
    fn flex_drape_nodes(
        &self,
        _spec: &crate::flex_drape::DrapeNodesSpec<'_, Self::Shape>,
    ) -> Result<crate::flex_drape::DrapeNodes, KernelError> {
        Err(KernelError::Unsupported("hanging flex items"))
    }

    // Many shapes' boxes at once (mitcad#1997).

    /// [`Kernel::bounding_box`] of each shape, in their order: the boxes a
    /// kernel can measure beside each other (a drawing view of hundreds of
    /// bodies fitted to its sheet). Unsupported where the caller asks
    /// shape by shape.
    fn bounding_boxes(
        &self,
        _shapes: &[&Self::Shape],
    ) -> Result<Vec<Option<BoundingBox>>, KernelError> {
        Err(KernelError::Unsupported("boxes of many shapes"))
    }

    /// [`Kernel::bounding_box`] of the shape placed by `placement`, a rigid
    /// motion or a map as [`Kernel::transform_shape`] takes it, along the
    /// axes it is placed in: exact, not the turned box of the shape. A
    /// kernel keeps what the next placement can use (mitcad#8051).
    /// Unsupported where the caller boxes a moved copy.
    fn placed_bounding_box(
        &self,
        _shape: &Self::Shape,
        _placement: &Transform,
    ) -> Result<Option<BoundingBox>, KernelError> {
        Err(KernelError::Unsupported("boxes of placed shapes"))
    }

    /// Measures shapes on all cores before they are asked for one after
    /// another (mitcad#8051): the integrals of
    /// [`Kernel::physical_properties`] and, with `boxes`, the box of
    /// [`Kernel::placed_bounding_box`] of each shape as its item places it,
    /// kept with the shape. A shape that cannot be measured is left for the
    /// call that asks for it; an error is a cancelled call, or Unsupported
    /// from a kernel that keeps no measures.
    fn measure_ahead(
        &self,
        _items: &[(&Self::Shape, Transform)],
        _boxes: bool,
    ) -> Result<(), KernelError> {
        Err(KernelError::Unsupported("measuring ahead"))
    }

    // Many shapes placed at once (mitcad#2021).

    /// [`Kernel::transform_shape`] of each shape by its transform, without
    /// renaming, in their order: the copies a kernel can make beside each
    /// other (a drawing view of hundreds of bodies placed by their
    /// occurrences), each the one made alone. Unsupported where the caller
    /// transforms shape by shape.
    fn transform_shapes(
        &self,
        _shapes: &[(&Self::Shape, &Transform)],
    ) -> Result<Vec<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("transforms of many shapes"))
    }

    // Surface groups of faces for model_render's edges (mitcad#2148).

    /// A surface number for each face, in the order [`Kernel::faces`]
    /// lists them: faces that the 3D view takes as one smooth surface share
    /// one (pieces of one face joined by an edge the view leaves out as a
    /// smooth seam; not pieces that lie on provably different analytic
    /// surfaces, such as a sweep's cylinder and the torus it runs into),
    /// every other face has its own. `model_render`'s raster draws an edge
    /// inside one group only where the surface creases. Unsupported where
    /// each face is its own.
    fn face_surface_groups(&self, _shape: &Self::Shape) -> Result<Vec<u32>, KernelError> {
        Err(KernelError::Unsupported("surface groups of faces"))
    }

    // Point Cloud Deviation (mitcad#2240): exact closest points on faces.

    /// Each point's distance (mm, never negative) from the faces named,
    /// every face of the shape when none is named, with the nearest point
    /// of them, solved on the exact faces, their edges and vertices (no
    /// tessellation). A name that finds no face of the shape is an error.
    fn boundary_nearest(
        &self,
        _shape: &Self::Shape,
        _faces: &[FaceName],
        _points: &[Vec3],
    ) -> Result<Vec<(f64, Vec3)>, KernelError> {
        Err(KernelError::Unsupported("closest points on faces"))
    }

    // Curves of free edges: a loft's section of a surface body's free
    // edges (mitcad#2395; `features/loft.rs`).

    /// The curves of the body's free edges that `opening` picks, as the
    /// surface features' openings pick them (the edges of the open boundary
    /// at its index among [`Kernel::open_boundaries`], of those only the
    /// ones bounding its faces when it names any, and of those the one
    /// nearest each of its points when it has any), in the boundary's
    /// order, each with the face it bounds. An index the body has no open
    /// boundary at is an error.
    fn opening_curves(
        &self,
        _shape: &Self::Shape,
        _opening: &crate::surface_modelling::OpeningEdges<'_>,
    ) -> Result<Vec<crate::surface_modelling::FreeEdgeCurve>, KernelError> {
        Err(KernelError::Unsupported("curves of free edges"))
    }

    // Triangle meshes with their faces: the colours of faces coloured on
    // their own in 3MF files (mitcad#2385; `exchange.rs`).

    /// [`Kernel::triangle_mesh`] with each triangle's face: the same mesh,
    /// and for each triangle the index of the face it lies on in the order
    /// [`Kernel::faces`] lists the faces (0 for a mesh body's).
    fn triangle_mesh_faces(
        &self,
        _shape: &Self::Shape,
        _tolerance: &MeshTolerance,
    ) -> Result<crate::exchange::FacedTriangleMesh, KernelError> {
        Err(KernelError::Unsupported("triangle meshes with their faces"))
    }

    /// [`Kernel::triangle_mesh_faces`] measured, as
    /// [`Kernel::measured_triangle_mesh`] is.
    fn measured_triangle_mesh_faces(
        &self,
        shape: &Self::Shape,
        tolerance: &crate::exchange::MeshTolerance,
    ) -> Result<crate::exchange::FacedTriangleMesh, KernelError> {
        self.triangle_mesh_faces(shape, tolerance)
    }

    // Curved sheet faces developed: Convert to Sheet Metal of cylindrical
    // and conical faces (mitcad#2435; `sheet/folded/curved.rs`).

    /// The faces `faces` of `shape` (every piece of each name), all on one
    /// cylinder or cone (stored so or as another surface within 1e-6 mm of
    /// it), or on one oblique cone (straight lines meeting at one apex over
    /// a circle, mitcad#2491), and joined at shared edges, developed at the
    /// neutral surface of
    /// a sheet `thickness` thick whose front they are, `neutral_depth` (K t)
    /// from its inner surface, in the chart
    /// [`crate::sheet_charts::SheetFaceDevelopment`] describes: the angle
    /// about the axis counted from where the faces start. Faces of other or
    /// several surfaces, faces not joined, running to a cone's apex or more
    /// than once round, and a name of no face are errors.
    fn sheet_face_development(
        &self,
        _shape: &Self::Shape,
        _faces: &[FaceName],
        _neutral_depth: f64,
        _thickness: f64,
    ) -> Result<crate::sheet_charts::SheetFaceDevelopment, KernelError> {
        Err(KernelError::Unsupported("developments of curved faces"))
    }

    /// How the face (every piece of the name) bends: its Gaussian
    /// curvature's largest magnitude over a grid of points inside it, and
    /// the size of its box. Zero for a face that lies flat without
    /// stretching (a plane, cylinder or cone).
    fn face_bending(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
    ) -> Result<crate::sheet_charts::FaceBending, KernelError> {
        Err(KernelError::Unsupported("the bending of faces"))
    }

    // Surface quality analyses (mitcad#2517; `surface_quality.rs`): the
    // curvature at a face mesh's vertices and the faces' iso curves.

    /// The faces named (every face of the shape when none is named, in the
    /// order [`Kernel::faces`] lists them) triangulated within the
    /// tolerance as [`Kernel::face_meshes`] triangulates them, each vertex
    /// with the surface's outward normal and its two principal curvatures
    /// ([`crate::surface_quality`]). A mesh body's faces are faceted, their
    /// curvatures NaN. A name that finds no face of the shape is an error.
    fn surface_samples(
        &self,
        _shape: &Self::Shape,
        _faces: &[FaceName],
        _tolerance: &MeshTolerance,
    ) -> Result<crate::surface_quality::SurfaceSamples, KernelError> {
        Err(KernelError::Unsupported("the curvature of faces"))
    }

    /// The iso curves of the faces named (every face when none is named):
    /// `count` along u and `count` along v per face, the held parameter at
    /// (i + 1) / (count + 1) of the face's range, trimmed to the face, as
    /// polylines within `deviation` mm of the curve, each point with the
    /// outward normal and the surface's normal curvature along the curve.
    /// A face without a surface (a mesh body's) has none; a name that finds
    /// no face of the shape is an error.
    fn face_isocurves(
        &self,
        _shape: &Self::Shape,
        _faces: &[FaceName],
        _count: u32,
        _deviation: f64,
    ) -> Result<Vec<crate::surface_quality::IsoCurve>, KernelError> {
        Err(KernelError::Unsupported("iso curves of faces"))
    }

    // Minimum Radius: the smallest radius of curvature of faces
    // (mitcad#2518; `FaceCurvature`).

    /// Each face's largest principal curvature over the face (its
    /// magnitude, 1/mm: one over the smallest radius of curvature) and the
    /// point where it is, in the shape's coordinates: every face of the
    /// shape when `faces` is empty, else every piece of each name, each
    /// face once, by its index in the order [`Kernel::faces`] lists the
    /// faces. A face that does not bend (a plane) has 0. A name of no face
    /// is an error.
    fn face_curvatures(
        &self,
        _shape: &Self::Shape,
        _faces: &[FaceName],
    ) -> Result<Vec<FaceCurvature>, KernelError> {
        Err(KernelError::Unsupported("the curvature of faces"))
    }

    // Isoparametric curves: a face's u or v curves as 3D curves
    // (mitcad#2522; `features::isoparametric_curve`).

    /// The curves of the face `face` of `shape` (every piece of the name,
    /// over the range of all of them) along which its surface parameter
    /// `held` keeps one value: one at each fraction (0 to 1) of the face's
    /// range of that parameter, or the one through the face's point
    /// nearest to a point ([`IsoPlace`]). Each curve is its pieces inside
    /// the face (a hole or a notch cuts it), in order along the other
    /// parameter: the surface's own iso curve, exact where it is a line,
    /// a circle or a B-spline. A fraction outside 0 to 1, a curve that
    /// runs nowhere inside the face and a name of no face are errors. The
    /// shape is left as it is.
    fn iso_curves(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
        _held: IsoParameter,
        _place: &IsoPlace,
    ) -> Result<Vec<IsoCurve>, KernelError> {
        Err(KernelError::Unsupported("isoparametric curves"))
    }

    // Sheet faces sampled for an approximate development by triangulation
    // (mitcad#2442; `sheet/folded/triangulated.rs`).

    /// Every piece of the face `face` of `shape` (a face the kernel split,
    /// as a loft splits a side where the other section has a vertex, has
    /// several), in the shape's face order, sampled over its surface's
    /// parameters ([`SheetFaceGrid`]): `rows + 1` rows of `columns + 1`
    /// points, at equal steps of each parameter over the piece's parameter
    /// bounds, with the normals out of the body and the piece's own area;
    /// with `edge_steps` above 0 also the piece's boundary, each edge at
    /// `edge_steps` equal steps of its parameter (mitcad#2558). A name of
    /// no face, and fewer than one column or row, are errors.
    fn sheet_face_grid(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
        _columns: usize,
        _rows: usize,
        _edge_steps: usize,
    ) -> Result<Vec<SheetFaceGrid>, KernelError> {
        Err(KernelError::Unsupported(
            "faces sampled over their parameters",
        ))
    }

    // Continuity Analysis: the continuity across a body's edges
    // (mitcad#2521; the `edge_continuity` query).

    /// The continuity across the edges named and every edge of the faces
    /// named (every edge of the shape when neither names any; degenerate
    /// edges left out): at `spec.samples` + 1 points along each edge, its
    /// ends included, the gap between its two faces, the angle between
    /// their normals and the difference of their normal curvatures across
    /// it, the worst of each, and the class it reaches within the
    /// tolerances ([`EdgeContinuity`]). A name that finds nothing on the
    /// shape is an error.
    fn edge_continuity(
        &self,
        _shape: &Self::Shape,
        _edges: &[EdgeName],
        _faces: &[FaceName],
        _spec: &ContinuitySpec,
    ) -> Result<Vec<EdgeContinuity>, KernelError> {
        Err(KernelError::Unsupported("continuity analysis"))
    }

    // Vertices by place: Replace Component matches a vertex of the old
    // component to the replacement's at the same place (mitcad#2677).

    /// Each vertex's name (as [`Kernel::vertex_point`] takes it; None for
    /// a vertex without one) and point in the shape's coordinates, in one
    /// pass. The shape is left as it is.
    fn vertex_positions(
        &self,
        _shape: &Self::Shape,
    ) -> Result<Vec<(Option<String>, Vec3)>, KernelError> {
        Err(KernelError::Unsupported("vertex positions"))
    }

    // Midsurface: the mid-surface of a thin-walled solid (mitcad#2643;
    // `features::midsurface`).

    /// The mid-surface of the solid `shape` as a surface body
    /// ([`Midsurface`]): without `pairs` its walls are searched for (a face
    /// and the face a line from it into the material along its normal
    /// first meets, offsets of each other at a constant distance or planes
    /// at a small angle, the wall thinner than the region where they face
    /// each other is wide); with `pairs` (a face and its opposite face)
    /// only those. Each wall gives the surface halfway between its faces
    /// over the region where they face each other, extended through the
    /// material where walls meet and trimmed where it meets the other
    /// walls' surfaces; the patches share their edges where they meet.
    /// Faces `<feature>:mid(<a face of the patch's first side>)`. A shape
    /// without a solid, a pair's name that finds no face and a solid with
    /// no wall (or no picked pair a wall) are errors. The shape is left as
    /// it is.
    fn midsurface(
        &self,
        _feature: FeatureUid,
        _shape: &Self::Shape,
        _pairs: &[(FaceName, FaceName)],
    ) -> Result<Midsurface<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("midsurface"))
    }

    // Solid offsets: a Combine cut's clearance grows temporary copies of
    // its tools (mitcad#2928; `features::combine`).

    /// The solid `body` grown by `distance` (mm, greater than zero) on every
    /// side: each face moved along its normal out of the material by the
    /// distance, the faces beside it extended along their own surfaces so
    /// that its edges stay sharp (a 10 mm pin grown by 0.15 mm is a
    /// 10.3 mm pin 0.3 mm longer). Each solid of a body of several is grown
    /// on its own. The faces keep their names; a face the offset makes from
    /// an edge or a vertex is `<feature>:offset(<edge or vertex>)`. A body
    /// without a solid and an offset whose faces do not close up are
    /// errors. The body is left as it is.
    fn offset_solid(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _distance: f64,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("solid offsets"))
    }

    // Pocket Insert (mitcad#3672).

    /// Extrudes the exact projected silhouette of a part in its target
    /// body's coordinates. The exit plane is `travel` from `axis_at`
    /// along `direction`. The start plane is through `axis_at`, or through
    /// the rearmost point of the part with `from_back`. Also reports
    /// whether the part's section on the axis plane covers the silhouette.
    fn insertion_prism(
        &self,
        _feature: FeatureUid,
        _part: &Self::Shape,
        _axis_at: Vec3,
        _direction: Vec3,
        _travel: f64,
        _from_back: bool,
    ) -> Result<(Self::Shape, bool), KernelError> {
        Err(KernelError::Unsupported("insertion prism"))
    }

    // What a shape's validity check finds (Convert Mesh's refusal of an
    // invalid solid says why, mitcad#3085).

    /// What the geometry kernel's checker finds wrong with the shape, each
    /// problem once, as `<sub-shape kind> <problem>` keys in snake case
    /// (`face self_intersecting_wire`, `edge free_edge`, `shell
    /// not_closed`); empty when [`Kernel::is_valid`] finds it valid. The
    /// keys are not for display: the model says them in words.
    fn validity_problems(&self, _shape: &Self::Shape) -> Result<Vec<String>, KernelError> {
        Err(KernelError::Unsupported("validity problems"))
    }

    // Check Geometry: what is wrong with a body's B-rep (mitcad#3113;
    // `GeometryCheckSpec`, `GeometryCheckReport`).

    /// What is wrong with the shape's B-rep within the spec's limits
    /// ([`GeometryCheckReport`]): its free edges as openings (expected of a
    /// surface body, invalid in a solid), gaps between free edges, edges of
    /// three or more faces and faces meeting at a vertex only, collapsed
    /// and small edges and faces, faces whose boundary crosses itself,
    /// faces crossing each other (when `intersections`), faces turned
    /// against their neighbours, solids inside out, and what else the
    /// kernel's checker finds; each finding with the faces, edges and
    /// vertices it is about by name and where it is, in the shape's
    /// coordinates. A mesh body is an error. The shape is left as it is.
    fn check_geometry(
        &self,
        _shape: &Self::Shape,
        _spec: &GeometryCheckSpec,
    ) -> Result<GeometryCheckReport, KernelError> {
        Err(KernelError::Unsupported("the check of a body's geometry"))
    }

    // Check Geometry: gaps between bodies (mitcad#3307; `BodyGapsReport`).

    /// The gaps between free edges of different bodies, each body placed
    /// by its transform: pairs of free edges within `spec.gap` of each
    /// other that run alongside each other, as [`Kernel::check_geometry`]
    /// finds them within one body (the gaps before a Stitch of several
    /// surface bodies). Each edge by name or by its opening in its body;
    /// the points and bounds where the bodies are placed. A mesh body is
    /// an error. The shapes are left as they are.
    fn check_gaps_between(
        &self,
        _bodies: &[(&Self::Shape, &Transform)],
        _spec: &GeometryCheckSpec,
    ) -> Result<BodyGapsReport, KernelError> {
        Err(KernelError::Unsupported("gaps between bodies"))
    }

    // Separate pieces of a body: Split Body's Separate Pieces keeps some
    // of them (mitcad#3208; `features::keep_pieces`).

    /// The pieces the shape is already made of, each a shape of its own
    /// with its faces' names, where it is in the shape, in a deterministic
    /// geometric order: each solid (also each solid of a compound solid),
    /// and each group of faces outside solids that are joined through
    /// shared edges (a sheet; several shells or faces of one group in one
    /// compound). Edges and vertices outside faces are no piece. A shape
    /// of one solid is one piece. The shape is left as it is.
    fn connected_pieces(&self, _shape: &Self::Shape) -> Result<Vec<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("the separate pieces of a body"))
    }

    // Profile offsets: a solid Extrude's or Revolve's profiles offset in
    // their sketch plane before the solid is built (mitcad#3211;
    // `features::profile_offset`).

    /// Each region offset in the frame's plane by `distance` mm: positive
    /// grows its area (the outer loop moves out, the holes shrink),
    /// negative shrinks it (the outer loop moves in, the holes grow).
    /// Corners stay sharp where the moved curves meet; curves the offset
    /// closes up are left out, and so is a hole an outward offset closes.
    /// Each region keeps its key; each segment the key of the source
    /// segment it comes from (a further piece of one with the next free
    /// `occurrence`), so the faces built of it are named as without the
    /// offset. Lines, arcs and circles stay exact; other curves become
    /// B-splines within 1e-6 mm. An inward offset that leaves nothing of a
    /// region or splits one into pieces is an error that says so in words.
    /// The regions are left as they are.
    fn offset_regions(
        &self,
        _frame: &SketchFrame,
        _regions: &[ProfileRegion],
        _distance: f64,
    ) -> Result<Vec<ProfileRegion>, KernelError> {
        Err(KernelError::Unsupported("profile offsets"))
    }

    // Reference collections: whole bodies, faces and curves of bodies
    // gathered as one body (mitcad#3360; `features::reference_geometry`).

    /// Copies of the edges `edges` names (each name one edge of the shape)
    /// as free curves of one new shape, in the order named: each edge's
    /// exact curve between its ends, without faces, apart from the others
    /// (edges that meet keep their own ends). The shape is left as it is.
    /// Copy k is named after `curves[k]` (mitcad#3441): a free curve has no
    /// faces to be named by, so its edge name is the pair of its own name,
    /// `E{<curve>|<curve>}`, which later operations carry (an instance
    /// wraps it as it wraps a face's name: `E{F9:inst1(<curve>)|…}`).
    /// `curves` is empty (copies without names) or one name per edge.
    fn edge_copies(
        &self,
        _shape: &Self::Shape,
        _edges: &[EdgeName],
        _curves: &[FaceName],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("copies of edges"))
    }

    /// How many edges of the shape bound no face: free curves, such as
    /// [`Kernel::edge_copies`] makes. 0 when every edge bounds a face.
    fn free_curve_count(&self, _shape: &Self::Shape) -> Result<usize, KernelError> {
        Err(KernelError::Unsupported("free curves"))
    }

    /// The own names of the shape's free curves (edges that bound no face)
    /// in the kernel's order of them, the order [`Kernel::brep_data`] and
    /// [`Kernel::import_brep`] keep (mitcad#3475): the `<curve>` of each
    /// one's edge name `E{<curve>|<curve>}` ([`Kernel::edge_copies`]), none
    /// for a free curve without a name of its own. As many as
    /// [`Kernel::free_curve_count`]. What a detached Reference Geometry
    /// keeps beside its B-rep data.
    fn free_curve_names(&self, _shape: &Self::Shape) -> Result<Vec<Option<FaceName>>, KernelError> {
        Err(KernelError::Unsupported("names of free curves"))
    }

    /// A new shape, the same as `shape` with its faces and other edges
    /// named as they are, whose free curve k (in
    /// [`Kernel::free_curve_names`]' order) carries `curves[k]` as its own
    /// name, none for `None` (mitcad#3475: a detached Reference Geometry's
    /// body read back from its kept B-rep data, whose curves lost their
    /// names). An error in words when the names are not one per free curve
    /// or two of them are the same. The shape is left as it is.
    fn with_free_curve_names(
        &self,
        _shape: &Self::Shape,
        _curves: &[Option<FaceName>],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("names of free curves"))
    }

    // Curves on faces: a free curve through points on a face and a curve
    // offset along a face (mitcad#3532; `features::curve_on_face`,
    // `features::offset_curve`).

    /// The curve on the face `face` of `shape` through `points` in order
    /// (at least two, in the shape's coordinates): each point taken to the
    /// face's point nearest to it, the curve a smooth spline through them
    /// in the face's own surface parameters (so it lies on the surface
    /// all along) as a 3D curve within 1e-6 mm of the surface. A face of
    /// several pieces takes the piece nearest to the first point. An error
    /// in words when the curve runs outside the face (across a hole, a
    /// notch or past its boundary) between two of its points, when two
    /// points come to the same place, and for a name of no face. The shape
    /// is left as it is.
    fn curve_on_face(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
        _points: &[Vec3],
    ) -> Result<Curve3, KernelError> {
        Err(KernelError::Unsupported("curves on faces"))
    }

    /// The curve `distance` mm from the chain `source` (curves end to end,
    /// each running along it, lying on the face) measured along the face
    /// `face` of `shape`, its pieces in order: from each place of the
    /// source the way along the face square to the source, to the left of
    /// its direction seen from outside the face for a positive distance and
    /// to the right for a negative one, followed over the surface (a
    /// geodesic step by step), each smooth run of the source one smooth
    /// curve on the surface within 1e-6 mm. Where the source turns at a
    /// corner (since the second round of mitcad#3532) the runs' offsets are
    /// cut where they cross on the side it turns to, and joined by an arc
    /// at the distance round the corner on the other. An error in words
    /// when the source does not lie on the face (within 0.01 mm), when the
    /// offset runs off the face (past its boundary or into a hole: the face
    /// cannot hold it at that distance), folds over itself or its runs meet
    /// nowhere at a corner, and for a name of no face. The shape and the
    /// curves are left as they are.
    fn offset_curve_on_face(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
        _source: &[crate::sweeps::PathCurve],
        _distance: f64,
    ) -> Result<Vec<Curve3>, KernelError> {
        Err(KernelError::Unsupported("offset curves on faces"))
    }

    // Free curves of given geometry: a sketch's curves written to an IGES
    // file as wire geometry (mitcad#3540; `exchange::sketch_iges`).

    /// One new shape of the curves as free curves (edges that bound no
    /// face, apart from each other, without names), one per curve in the
    /// order given, each the exact curve where it is: what
    /// [`Kernel::write_file`] writes to STEP, IGES and BRep files as a body
    /// of curves only ([`Kernel::free_curve_count`] counts them). No
    /// curves, a point, a curve without length and inconsistent data are
    /// errors in words.
    fn free_curves(&self, _curves: &[Curve3]) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("free curves of given geometry"))
    }

    // Extend up to an object (mitcad#3666; `features::extend_surface`).

    /// The body with the faces along the edges (picked as
    /// [`Kernel::extend_surface`] picks them) continued in `mode` up to the
    /// target ([`crate::surface_modelling::ExtendTarget`]): each face
    /// extended far enough to pass it, cut where the target meets its
    /// continuation, and the side holding the face kept. The body keeps its
    /// faces' names. An error in words when the target does not meet a
    /// face's continuation, meets only part of it (the surface would run on
    /// past it beside it) or crosses the face itself. The body and the
    /// target are left as they are.
    fn extend_surface_to(
        &self,
        _body: &Self::Shape,
        _edges: &[EdgeName],
        _openings: &[crate::surface_modelling::OpeningEdges<'_>],
        _target: &crate::surface_modelling::ExtendTarget<'_, Self::Shape>,
        _mode: crate::surface_modelling::ExtendMode,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported(
            "surface extensions up to an object",
        ))
    }

    // Shell of a threaded body whose wall follows the thread (mitcad#3733;
    // `features::shell`).

    /// The shell `shell` (a closed void) of `threaded`, the body `plain`
    /// with the modelled thread `spec` (one external straight thread on one
    /// face, its faces named as `plain` names them) built on it, whose
    /// wall `wall` is thinner than the thread is deep: the inside of the
    /// wall follows the thread (the offset of the threaded body, corners
    /// sharp). `hollow_plain` is `plain` with the same shell. The void's
    /// faces along the thread are named `<shell>:offset(<thread's faces'
    /// name>)#k`, the others as `hollow_plain`'s void names them; the
    /// body's faces keep their names. An error in words for a thread it
    /// does not take or a wall it cannot build. The inputs are left as they
    /// are.
    fn threaded_shell(
        &self,
        _shell: FeatureUid,
        _threaded: &Self::Shape,
        _plain: &Self::Shape,
        _hollow_plain: &Self::Shape,
        _spec: &ThreadSpec<'_>,
        _wall: f64,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported(
            "shells whose wall follows a thread",
        ))
    }

    // The order of a split face's pieces: a pattern built once numbers its
    // copies' pieces as the copy-by-copy build does (mitcad#3751,
    // `features/copy_once.rs`).

    /// The faces at these indices of [`Kernel::faces`]' order in the order
    /// in which the kernel numbers the pieces that share a name (`#0`,
    /// `#1`, … where an operation leaves a face in pieces; the order a
    /// reference to their name finds them in): their positions in
    /// `faces`, each once. The order depends on where the faces lie, so
    /// the pieces of a moved copy may come in another order than the
    /// original's. An index of no face is an error.
    fn piece_order(
        &self,
        _shape: &Self::Shape,
        _faces: &[usize],
    ) -> Result<Vec<usize>, KernelError> {
        Err(KernelError::Unsupported(
            "the order of a split face's pieces",
        ))
    }

    // Copies glued onto a body: a pattern built once joins its copies of
    // added material (mitcad#3815, `features/copy_once.rs`).

    /// The join of `tool` with `body` where the two only touch, glued: the
    /// edges and vertices of each are intersected with the other's faces,
    /// no faces with faces, so a face of the tool that leaves a face of the
    /// body tangentially along an edge on it (a rounding at a feature's
    /// foot) is kept as it is, where the exact join works that contact out
    /// again only to the kernel's tolerance. None unless the result is
    /// their union: one valid solid of both, no material in common, the
    /// volumes added up. Face names carry through as in
    /// [`Kernel::boolean`].
    fn glued_join(
        &self,
        _body: &Self::Shape,
        _tool: &Self::Shape,
    ) -> Result<Option<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("glued joins"))
    }

    // Symmetry Check: a body's faces by how their mirror images in a plane
    // lie on the body's own faces (mitcad#3867, `symmetry_check` query).

    /// Every face of the shape (in the order [`Kernel::faces`] lists them)
    /// with its class about the plane through `origin` with `normal` (the
    /// shape's own coordinates): [`SymmetryClass::Symmetric`] when the
    /// mirror image of every point of the face, its boundary included, lies
    /// within `tolerance` (mm) of the union of the shape's faces,
    /// [`SymmetryClass::Unique`] when no point's does,
    /// [`SymmetryClass::Asymmetric`] otherwise. Decided on the exact faces,
    /// never on a mesh; a tolerance the kernel cannot take or a face whose
    /// class it cannot establish is an error in words.
    fn symmetry_faces(
        &self,
        _shape: &Self::Shape,
        _origin: [f64; 3],
        _normal: [f64; 3],
        _tolerance: f64,
    ) -> Result<Vec<FaceSymmetry>, KernelError> {
        Err(KernelError::Unsupported("symmetry check"))
    }

    /// The first of the planes through `origin` with `normals` that every
    /// face of the shape is [`SymmetryClass::Symmetric`] about
    /// ([`Kernel::symmetry_faces`]' class, by its rules and its tolerance),
    /// for one that needs only a yes or no per plane (a Mirror of
    /// components, mitcad#6117): a plane is given up at the first face found
    /// not symmetric, and the whole test has a limit of work, past which it
    /// leaves the planes left open ([`SymmetricPlane::ran_out`]). A plane
    /// it cannot decide is passed over; an error is a tolerance the kernel
    /// cannot take, or a cancelled test.
    fn symmetric_plane(
        &self,
        _shape: &Self::Shape,
        _origin: [f64; 3],
        _normals: &[[f64; 3]],
        _tolerance: f64,
    ) -> Result<SymmetricPlane, KernelError> {
        Err(KernelError::Unsupported("symmetry test"))
    }

    /// The centroid of a face's area (all the pieces of a split face's
    /// name together), in the shape's coordinates: where a symmetry
    /// plane between two faces passes.
    fn face_centroid(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
    ) -> Result<[f64; 3], KernelError> {
        Err(KernelError::Unsupported("face centroids"))
    }

    // Vertex chamfers: corners of a solid cut off (mitcad#3943, the
    // chamfer's vertex form).

    /// Cuts each corner ([`VertexChamfer`]) off the body: the tetrahedron
    /// between the vertex and the points at its distances along its three
    /// edges, measured on the body as given. Every corner is an outside
    /// corner of three straight edges and three planar faces of one valid
    /// closed solid; a cut that would reach any other face or edge of the
    /// body, another corner's cut or the far end of its edge is refused,
    /// and so is every corner when one is (an error in words whose places
    /// name the vertex and the edge, face or other vertex). New faces are
    /// `<feature>:vertex(<vertex>)`, the vertex named as the body names it;
    /// the body's faces keep their names, so the shortened edges keep
    /// theirs.
    fn vertex_chamfer(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _corners: &[VertexChamfer<'_>],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("vertex chamfer"))
    }

    // Setback distances per corner of fillets and chamfers (mitcad#3952,
    // `features/fillet.rs`, `features/chamfer.rs`).

    /// As [`Kernel::fillet`], with the setback asked for at each listed
    /// vertex in place of the worked-out one there: a setback corner's
    /// (without rolling ball corners) or a curvature continuous corner's.
    /// The worked-out setbacks are all worked out (and shared out between
    /// the two ends of an edge) first and kept at the vertices not listed.
    /// Refused in words where a distance is not above zero, a vertex is
    /// listed twice, is not of the body or no corner the fillet sets back,
    /// where the roundings reach past the setback, an edge or rounding is
    /// shorter than it, or an edge with a listed vertex at an end has none
    /// of its length left between its two ends' setbacks.
    fn fillet_with_setbacks(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _sets: &[FilletSet<'_>],
        _rolling_ball_corners: bool,
        _setbacks: &[CornerSetback],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported(
            "setback distances of fillet corners",
        ))
    }

    /// As [`Kernel::chamfer`] with blend corners, with the setback asked
    /// for at each listed vertex, as [`Kernel::fillet_with_setbacks`].
    fn chamfer_with_setbacks(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _sets: &[Chamfer<'_>],
        _corner: ChamferCorner,
        _setbacks: &[CornerSetback],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported(
            "setback distances of chamfer corners",
        ))
    }

    /// The corners the fillet of these sets sets back (its setback and
    /// curvature continuous corners), each with the setback the fillet
    /// works out there, also where its patch cannot be built at that
    /// setback; in the body's order of the vertices.
    fn fillet_setback_corners(
        &self,
        _body: &Self::Shape,
        _sets: &[FilletSet<'_>],
        _rolling_ball_corners: bool,
    ) -> Result<Vec<CornerSetback>, KernelError> {
        Err(KernelError::Unsupported(
            "setback distances of fillet corners",
        ))
    }

    /// The blend corners of the chamfer of these sets, as
    /// [`Kernel::fillet_setback_corners`]; none for other corner types.
    fn chamfer_setback_corners(
        &self,
        _body: &Self::Shape,
        _sets: &[Chamfer<'_>],
        _corner: ChamferCorner,
    ) -> Result<Vec<CornerSetback>, KernelError> {
        Err(KernelError::Unsupported(
            "setback distances of chamfer corners",
        ))
    }

    // Curves on faces with held ends (mitcad#4145; `features::curve_on_face`).

    /// As [`Kernel::curve_on_face`], each end held as `ends` (the start's,
    /// then the end's) says ([`FaceCurveEnd`]): a held end's point (the
    /// first or the last of `points`) must lie on the face within 0.01 mm
    /// and the curve runs through it exactly; a Tangent end leaves (the
    /// start) or arrives (the end) in the given direction carried into the
    /// face's tangent plane there, and a Curvature end also bends there as
    /// the given curvature vector does in that plane (the bend across the
    /// face is the face's own). The fit in the face's surface parameters
    /// takes the ends' first and second derivatives, mapped from space
    /// through the surface's first and second derivatives. An error in
    /// words, with the place, when a held point is off the face or a
    /// direction stands square to the face, and as the curve without held
    /// ends otherwise. The shape is left as it is.
    fn curve_on_face_with_ends(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
        _points: &[Vec3],
        _ends: &[FaceCurveEnd; 2],
    ) -> Result<Curve3, KernelError> {
        Err(KernelError::Unsupported("held ends of curves on faces"))
    }

    // Faces laid flat at their own size: Export Face as DXF of cylindrical
    // and conical faces (mitcad#4131; `model-api/src/cut_sheets.rs`).

    /// The face (every piece of the name) of `shape` on a cylinder or cone
    /// laid flat at its own surface, in the chart
    /// [`Kernel::sheet_face_development`] gives with the neutral surface on
    /// the face: a cylinder's `(angle * radius, along the axis)`, a cone's
    /// development about its own apex (`origin`), lines and arcs where the
    /// edges develop to them. A cone's face may reach its apex, which lies
    /// at the chart's origin. A face of another surface (one that bends two
    /// ways), one that meets the apex more than once and a name of no face
    /// are errors.
    fn face_development(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
    ) -> Result<crate::sheet_charts::SheetFaceDevelopment, KernelError> {
        Err(KernelError::Unsupported("faces laid flat"))
    }

    // Sketches on general cones and cylinders (mitcad#4290;
    // `crate::developed`): a face's straight lines, profiles raised on such
    // a face and bands along curves on it.

    /// How the face `face` of `shape` (its first piece) is made of straight
    /// lines ([`FaceRulings`]): through one point (a general cone), all
    /// parallel (a general cylinder), otherwise developable or not, or none
    /// (a face that bends two ways). The shape is left as it is; a name of
    /// no face is an error.
    fn face_rulings(
        &self,
        _shape: &Self::Shape,
        _face: &FaceName,
    ) -> Result<FaceRulings, KernelError> {
        Err(KernelError::Unsupported("the straight lines of faces"))
    }

    /// The tool of regions drawn on a face of a body raised out of the
    /// material or sunk into it along the face's normals
    /// ([`FaceEmbossSpec`]): its foot on the face's own surface, its top on
    /// that surface moved `offset` along its normals (bounded by the
    /// images of a tapered region's [`FaceRegion::tops`], mitcad#4312),
    /// the walls ruled between them; faces named as an extrusion's,
    /// `<feature>:side(<curve name>)`, `start(<region>)` (the foot) and
    /// `end(<region>)` (the top).
    /// The body is not changed.
    fn face_emboss(
        &self,
        _spec: &FaceEmbossSpec<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("profiles raised on a face"))
    }

    /// A surface body of one ruled band per [`RuledBand`], each between its
    /// two curves (points of the same parameter joined by straight lines),
    /// faces `<feature>:band(<name>)`.
    fn ruled_bands(
        &self,
        _feature: FeatureUid,
        _bands: &[RuledBand],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("ruled bands"))
    }

    // Replace face carrying its tangent chain (mitcad#4429;
    // `features/replace_face.rs`).

    /// Replaces the faces with the target as [`Kernel::replace_faces`] does,
    /// the faces joined to them through smooth edges (its tangent chain)
    /// moved with them by the same translation instead of replaced by the
    /// target: a block's top with rounded long edges raised onto a plane
    /// keeps its rounds, raised with it, and the sides tangent to them
    /// extend. The faces replaced are flat, in one plane parallel to the
    /// target (a plane, a flat face or a body whose faces lie in one
    /// plane); others are refused. Where no face is tangent to them, the
    /// result is `replace_faces` without the chain. The new face is
    /// `<feature>:replace(<face>)`; the other faces keep their names.
    fn replace_faces_carrying_tangent(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _faces: &[FaceName],
        _target: &ToolInput<'_, Self::Shape>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported(
            "replace face carrying its tangent faces",
        ))
    }

    // Offset face carrying its tangent chain (mitcad#4531;
    // `features/offset_face.rs`).

    /// Offsets the faces as [`Kernel::offset_faces`] does, and with them the
    /// faces joined to them through smooth edges that run along the
    /// direction every chosen face runs along (the walls round a pocket's
    /// corners beside a chosen wall and its corner roundings). The
    /// roundings across that direction beside them (along a pocket's rim
    /// and at its foot) stay roundings of their own radius between the
    /// moved face and the face that stays: they are made again there.
    /// Where the faces share no such direction they move alone. The faces
    /// keep their names.
    fn offset_faces_carrying_tangent(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _faces: &[FaceName],
        _distance: f64,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported(
            "offset faces carrying their tangent faces",
        ))
    }

    // Curves across several faces (mitcad#4640; `features::curve_on_face`).

    /// The curve on the faces `faces` of `shape` (two or more, joined into
    /// one through edges they share) through `points` in order, each end
    /// held as `ends` says ([`Kernel::curve_on_face_with_ends`]; free ends
    /// for none): each point belongs to the chosen face nearest to it and
    /// is taken to that face's nearest point; the points of one face in a
    /// row are fitted in its surface parameters, and where the next point
    /// lies on another face the curve crosses an edge the two share, at the
    /// place a provisional fit through all the points finds, with the same
    /// place, direction and curvature along the faces on both sides
    /// (carried over a sharp edge as the faces would unfold), all pieces
    /// joined into one 3D curve. An error in words, with the faces, when
    /// the faces do not meet at edges, when two points one after the other
    /// lie on faces that share no edge, and as
    /// [`Kernel::curve_on_face_with_ends`] otherwise. The shape is left as
    /// it is.
    fn curve_on_faces(
        &self,
        _shape: &Self::Shape,
        _faces: &[FaceName],
        _points: &[Vec3],
        _ends: &[FaceCurveEnd; 2],
    ) -> Result<Curve3, KernelError> {
        Err(KernelError::Unsupported("curves on several faces"))
    }

    // Knurls (mitcad#4614; `features/knurl.rs`).

    /// The body with knurled bands on cylindrical faces ([`KnurlSpec`]):
    /// each band built at once over the developed face, its ring of
    /// material cut out of the body and the knurled band glued in its
    /// place; with the knurled bands alone, for the preview. Faces of the
    /// knurl are named `<feature>:knurl(<face>)#k`, the grooves' end walls
    /// `<feature>:knurl_end_low(<face>)` and `..._high(<face>)`. A face that
    /// is not cylindrical or is a hole's wall, a band past the face's ends,
    /// grooves too deep for their spacing and material under the face that
    /// is not whole all round the band are refused in words. The body is
    /// not changed.
    fn knurl(
        &self,
        _body: &Self::Shape,
        _spec: &KnurlSpec<'_>,
    ) -> Result<Knurled<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("knurls"))
    }

    // Sketch curves the kernel cannot build (mitcad#4817;
    // `features::sketch`).

    /// Why the kernel cannot build `curve` as an edge (as the view draws a
    /// sketch's curves and the profiles are built), in words; None when it
    /// can. The sketch's recompute names a curve it cannot build in its
    /// warnings instead of the curve vanishing from the view.
    fn curve_refusal(&self, _curve: &Curve3) -> Result<Option<String>, KernelError> {
        Err(KernelError::Unsupported(
            "checking that a curve can be built",
        ))
    }

    // Faces narrower than a tolerance (mitcad#4822; the import's stored
    // bodies before an item runs on them).

    /// `body` with each face narrower than `tolerance` (mm) turned into one
    /// edge: a face every point of whose edges lies within `tolerance` of
    /// another of its edges (both sides of the band within the tolerance of
    /// each other along its whole length; on the face's own outline where
    /// its edges' 3D curves lie off it by more than `tolerance`,
    /// mitcad#5157), and whose area is at most
    /// `tolerance` times half its perimeter, is taken out of its shell where
    /// the kernel's shape check finds its solid invalid at it (a sliver; a
    /// valid solid keeps its narrow faces, they are its own), and the faces
    /// around it are sewn within `tolerance`, its ends' vertices merged. A
    /// new body is built; the body is not changed. Ok(None) when the body
    /// has no such face. Fails when a shell does not close again.
    fn clean_sliver_faces(
        &self,
        _body: &Self::Shape,
        _tolerance: f64,
    ) -> Result<Option<SliverCleaned<Self::Shape>>, KernelError> {
        Err(KernelError::Unsupported(
            "faces narrower than a tolerance taken out",
        ))
    }

    // The widest edge a change added (mitcad#4837; the .f3d import's change
    // check, `geometric.rs`).

    /// [`Kernel::changed_volume`] with the largest tolerance of an edge of
    /// the faces the change added, mm (0 when it added none): an edge the
    /// geometry kernel left off its faces and widened its tolerance to
    /// cover the gap (a rounding's end built wrongly), as opposed to the
    /// micrometres a stored or walked face's edges carry.
    fn changed_volume_and_widest_edge(
        &self,
        _before: &[&Self::Shape],
        _after: &[&Self::Shape],
    ) -> Result<(f64, f64, f64), KernelError> {
        // (The same words as `changed_volume`'s: what is missing is the
        // changed volume.)
        Err(KernelError::Unsupported("changed volume"))
    }

    // Sketch section reads that go on past a cancel (mitcad#4163;
    // `crate::abandon::continued`).

    /// [`Kernel::section_curves`] of the whole of `shape` for a read that
    /// gives way to the user's next edit (the sketch's section snaps): in an
    /// interruptible scope ([`Kernel::interruptible`]), the section runs so
    /// that the monitor's cancel fails this call as cancelled at once while
    /// the section goes on, and a later call with the same `key` takes its
    /// result instead of starting again, so that a body whose section takes
    /// longer than the time between two edits still completes. The section
    /// reads a detached copy of the shape, never the shape the caller goes
    /// on using. Outside an interruptible scope as `section_curves`.
    /// Kernels that cannot: `Unsupported`, and the caller uses
    /// `section_curves`.
    fn continued_section_curves(
        &self,
        _shape: &Self::Shape,
        _plane: &DatumPlane,
        _key: crate::abandon::ContinuedKey,
    ) -> Result<Vec<SectionCurve>, KernelError> {
        Err(KernelError::Unsupported(
            "sections that go on past a cancel",
        ))
    }

    // A study's glyphs read in the background (mitcad#8221;
    // `crate::abandon::continued`).

    /// [`Kernel::triangle_mesh_faces`] for a read that gives way to the
    /// user's next action (the glyphs of a simulation study), as
    /// [`Kernel::continued_section_curves`] is of a section: in an
    /// interruptible scope the monitor's cancel fails this call as cancelled
    /// at once while the triangulation goes on over a copy of the shape, a
    /// later call with the same `key` takes its result, and one that runs for
    /// the kernel's time limit is given up. Outside an interruptible scope as
    /// `triangle_mesh_faces`. Kernels that cannot: `Unsupported`, and the
    /// caller uses `triangle_mesh_faces`.
    fn continued_triangle_mesh_faces(
        &self,
        _shape: &Self::Shape,
        _tolerance: &MeshTolerance,
        _key: crate::abandon::ContinuedKey,
    ) -> Result<crate::exchange::FacedTriangleMesh, KernelError> {
        Err(KernelError::Unsupported(
            "triangulations that go on past a cancel",
        ))
    }

    // Wrap Body: bodies bent round an axis (mitcad#5024;
    // `features/wrap_body.rs`).

    /// The body bent round the axis of [`WrapBodySpec`]: a point at s
    /// across the axis in the neutral plane (from the line under the axis),
    /// t along it and h from the plane away from the axis goes to the angle
    /// s / radius about the axis at the radius radius + h, t along the axis
    /// as before. Planar faces parallel to the neutral plane become exact
    /// cylinders, planar faces across the axis stay planes, lines along the
    /// axis stay lines; other faces and edges are B-splines within 1e-7 of
    /// the body's size (at most 1e-5 mm or a millionth of the size). The
    /// faces keep their names. A body that reaches the axis, wider across
    /// it than a full turn, an axis not parallel to the plane and a mesh
    /// body are refused in words. The body is not changed. With
    /// `full_turn` (mitcad#5420) a solid's ends meet and are joined: one
    /// closed ring, without the two coincident end faces.
    fn wrap_body(
        &self,
        _body: &Self::Shape,
        _spec: &WrapBodySpec,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("wrapping bodies round an axis"))
    }

    /// The body's box in the wrap's coordinates
    /// ([`WrapBodySpec::to_local`]): x across the axis (s), y along it (t),
    /// z away from it (h); None for an empty body. The radius does not
    /// matter. A kernel that bends the body after it from the same measure
    /// makes it once (mitcad#7461).
    fn wrap_extent(
        &self,
        body: &Self::Shape,
        spec: &WrapBodySpec,
    ) -> Result<Option<BoundingBox>, KernelError> {
        self.bounding_box(&self.move_shape(body, &spec.to_local(), None)?)
    }

    // Split Face along curves lying on the faces: a curve feature's curve
    // (mitcad#5358; `features/cut_tool.rs`). Trim's is
    // `TrimTool::OnSurface` of [`Kernel::trim_surface`].

    /// The named faces split where the chains lie on them, with no sweep,
    /// as [`Kernel::split_faces`] splits them along a tool: the body's shape
    /// does not change, the pieces of each face keep its name with `#k`,
    /// and other faces stay whole. The chains must lie on the body within
    /// 0.01 mm, else the split is refused in words; parts of them on other
    /// faces cut nothing. With `extend` an open chain is lengthened at each
    /// free end along the surface to the boundary of the face it ends on.
    /// Every named face must be split, else the split is refused in words.
    fn split_faces_along_curves(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _faces: &[FaceName],
        _chains: &[Vec<crate::sweeps::PathCurve>],
        _extend: bool,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported(
            "splitting faces along curves on them",
        ))
    }

    // Face sets: the edges a boundary of several faces is made of
    // (mitcad#5629; `features/measured_parameter/boundary.rs`).

    /// The faces the names find (every piece of each name), by their index
    /// among the body's faces, each once, and every edge of the body that
    /// lies on one of them at least ([`FaceSetEdge`]): the faces it lies
    /// between, its end vertices, its length and whether it lies on the
    /// outer wire of a face of the set. A name that finds no face is an
    /// error. The body is not changed.
    fn face_set_edges(
        &self,
        _shape: &Self::Shape,
        _faces: &[FaceName],
    ) -> Result<FaceSetEdges, KernelError> {
        Err(KernelError::Unsupported("the boundary of a set of faces"))
    }

    // Face names alone (mitcad#5754; `document/feature_appearances.rs`):
    // the faces a feature identifies, read at every Timeline hover and
    // refresh, without the surfaces and areas `faces` measures.

    /// The names of each face, in [`Kernel::faces`]' order (each face's
    /// sorted; empty for an unnamed face). A kernel without it is read
    /// through `faces`.
    fn face_name_lists(&self, _shape: &Self::Shape) -> Result<Vec<Vec<String>>, KernelError> {
        Err(KernelError::Unsupported("face names alone"))
    }

    // Chamfers that keep the strips they leave (an importer's replay,
    // mitcad#5849; `features/chamfer.rs`).

    /// [`Kernel::chamfer_with_setbacks`] (with no setbacks
    /// [`Kernel::chamfer`]), except where a bevel built at its exact size
    /// goes past a narrow face and leaves a strip of that face beside it,
    /// every such strip at least `kept_strip` mm wide: the strips stay, as
    /// the exact geometry has them, where `chamfer` takes them away with
    /// the face (mitcad#1783: a chamfer about as wide as its face takes all
    /// of it). A chamfer that leaves no such strip is `chamfer`'s. A kernel
    /// without it: `Unsupported`, and the caller uses `chamfer`.
    fn chamfer_keeping_strips(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _sets: &[Chamfer<'_>],
        _corner: ChamferCorner,
        _setbacks: &[CornerSetback],
        _kept_strip: f64,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported(
            "chamfers that keep the strips they leave",
        ))
    }

    // Two roundings wider than a narrow face (mitcad#5622;
    // `features/fillet.rs`, `NarrowFaceRide`).

    /// As [`Kernel::fillet_with_setbacks`] (as [`Kernel::fillet`] where
    /// `setbacks` is empty), with the older section where two convex
    /// roundings of a strip between parallel faces together reach across
    /// it: between half and the full width of the strip the later rounding
    /// rolls on the earlier one's contact line on it, lopsided and in the
    /// order of the edges (the bodies stored in `.f3d` designs, and fillets
    /// saved before mitcad#5622). [`Kernel::fillet`] makes the two meet on
    /// the strip's middle line there. A kernel without that older section
    /// builds its own: the default is the plain fillet, so that a kernel
    /// needs nothing more for it (an exception to the `Unsupported`
    /// default: the fillet is supported, only its section differs).
    fn fillet_on_contact_lines(
        &self,
        feature: FeatureUid,
        body: &Self::Shape,
        sets: &[FilletSet<'_>],
        rolling_ball_corners: bool,
        setbacks: &[CornerSetback],
    ) -> Result<Self::Shape, KernelError> {
        if setbacks.is_empty() {
            self.fillet(feature, body, sets, rolling_ball_corners)
        } else {
            self.fillet_with_setbacks(feature, body, sets, rolling_ball_corners, setbacks)
        }
    }

    // Flat layers united in their plane (mitcad#5994; a circuit board's
    // copper and silkscreen, `document/board_design.rs`).

    /// [`Kernel::unite`] of shapes whose solids are each a straight prism
    /// between the planes z = `z0` and z = `z1` (caps on those planes,
    /// side walls along the z axis): the shapes' caps united in the plane
    /// and swept through the layer once, the same material as their union
    /// in one solid per connected island, without face names. An error
    /// when a shape is not such a prism or the union in the plane fails; a
    /// kernel without it: `Unsupported`. Either way the caller uses
    /// [`Kernel::unite`].
    fn unite_flat_layer(
        &self,
        _shapes: &[&Self::Shape],
        _layer: [f64; 2],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported(
            "unions of flat layers in their plane",
        ))
    }

    // An importer's fillet (mitcad#5974; `features/fillet.rs`).

    /// As [`Kernel::fillet_on_contact_lines`], for a fillet of an
    /// importer's document (its join tolerance set) that keeps the
    /// contact-line ride: a result whose edges' curves end away from their
    /// vertices by more than a small share of the fillet's smallest radius
    /// is kept, and says so among its infos ([`Kernel::infos`]), where
    /// [`Kernel::fillet_on_contact_lines`] refuses it in words. The bodies
    /// stored in imported files have such ends, so the import keeps the
    /// rounding they have and its trace records it. A kernel without it
    /// gives `Unsupported`, and the fillet is built as
    /// [`Kernel::fillet_on_contact_lines`] builds it.
    fn fillet_as_imported(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _sets: &[FilletSet<'_>],
        _rolling_ball_corners: bool,
        _setbacks: &[CornerSetback],
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("an importer's fillet"))
    }

    // Whether bodies touch within a distance (mitcad#6061;
    // `features/combine.rs`).

    /// Whether two bodies come within `distance` (mm) of each other, one
    /// inside the other counting: what [`Kernel::measure_between`]'s
    /// distance and `inside` tell, without measuring how far apart they
    /// are. For a yes or no about large bodies, whose exact distance
    /// measures every pair of faces and edges that may be the nearest.
    fn touch_within(
        &self,
        _a: &Self::Shape,
        _b: &Self::Shape,
        _distance: f64,
    ) -> Result<bool, KernelError> {
        Err(KernelError::Unsupported("measurement"))
    }

    // A loft's connection lines (mitcad#4669; `features/loft.rs`).

    /// The connection lines of `tool`, a loft [`Kernel::loft`] built from
    /// `spec`: its edges that run from section to section (between side
    /// faces, a side's seam too), not those lying on a section (the caps'
    /// and the sections' own edges, within 0.01 mm of a section), each as
    /// points along it from one end to the other. Read only: the loft
    /// panel's preview draws them.
    fn loft_connections(
        &self,
        _tool: &Self::Shape,
        _spec: &LoftSpec<'_, Self::Shape>,
    ) -> Result<Vec<Vec<[f64; 3]>>, KernelError> {
        Err(KernelError::Unsupported("loft connection lines"))
    }

    // A copied design's results under its copy's names (mitcad#6081;
    // `recompute/copied.rs`).

    /// `shape` as the copies of the features that made it make it: the same
    /// B-rep, shared, with every name it carries (of its faces, and those of
    /// open edges and free curves) replaced by what `renamed` gives for it.
    /// `features` pairs the features with their copies. An error when
    /// `renamed` gives none for a name. The shape is left as it is.
    fn copied_shape(
        &self,
        _shape: &Self::Shape,
        _features: &std::collections::BTreeMap<FeatureUid, FeatureUid>,
        _renamed: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("shapes under a copy's names"))
    }

    // Surface types of faces: Surface Type Analysis (mitcad#5960;
    // `document/surface_type_analysis.rs`).

    /// Each face's surface type, in [`Kernel::faces`]' order
    /// ([`FaceSurfaceType`]): its stored surface's, and for a B-spline or
    /// Bezier face that lies within 1e-7 mm of a plane, cylinder, cone,
    /// sphere or torus all over, that surface's. The body is not changed.
    fn face_surface_types(
        &self,
        _shape: &Self::Shape,
    ) -> Result<Vec<FaceSurfaceType>, KernelError> {
        Err(KernelError::Unsupported("surface types of faces"))
    }

    // Flatten: faces laid flat as one net (mitcad#6260;
    // `features/flatten.rs`).

    /// The faces of [`FlattenSpec`] laid flat as one net, a surface body
    /// whose faces lie in one plane, `<feature>:flat(<face>)`: each at its
    /// own size, a flat face as it is, a cylindrical or conical one by the
    /// development of [`Kernel::face_development`] (a cone's tip included),
    /// joined across the edges they share but the cut ones, without any
    /// allowance; and the folds between them. A face that closes round its
    /// axis opens at its own seam, or along its straight line through
    /// `seam`. Refused in words, with the places: a face curved two ways or
    /// on no cylinder or cone, faces not joined, edges the faces do not lie
    /// joined along, a `seam` on no closed face and faces that would lie
    /// over each other. The body is not changed.
    fn flatten_faces(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _spec: &FlattenSpec<'_>,
    ) -> Result<Flattened<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("laying faces flat as one net"))
    }

    // An open edge measured: Measure on a surface body's free edge
    // (mitcad#6374; `features::sheet_edges::single_free_edge`).

    /// The one free edge of the body that `opening` picks (as
    /// [`Kernel::opening_curves`] picks them; one point picks one edge),
    /// copied as the only edge of a new shape without faces: its exact
    /// curve between its ends, where it is in the body, named
    /// `E{<curve>|<curve>}` as [`Kernel::edge_copies`] names a copy, so
    /// that it is measured by that name as any edge. An error when the
    /// body has no such opening, or the opening picks no edge or several.
    /// The shape is left as it is.
    fn free_edge_copy(
        &self,
        _shape: &Self::Shape,
        _opening: &crate::surface_modelling::OpeningEdges<'_>,
        _curve: &FaceName,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("copies of open edges"))
    }

    // Where a body's copies lie (mitcad#6249; the `.f3d` import's check of
    // a pattern).

    /// The second moments of a solid's volume about the origin: the
    /// integrals of x², y², z², yz, xz and xy (mm⁵). Copies moved evenly to
    /// both sides of a middle change these, and neither the volume, the
    /// area nor the centre.
    fn second_moments(&self, _shape: &Self::Shape) -> Result<[f64; 6], KernelError> {
        Err(KernelError::Unsupported("second moments"))
    }

    // Mating cosmetic threads in the interference check (mitcad#6575).

    /// `overlap`, two bodies' common solid ([`Interference::shape`]),
    /// without what of it lies in `rings`: where cosmetic threads that mate
    /// overlap by design. Rings that lie in each other count once. Each ring
    /// is taken larger by the overlap's own tolerance and by nothing else;
    /// an overlap too inexact for that, or one whose two parts do not add up
    /// to it, is an error, never a guess.
    fn without_rings(
        &self,
        _overlap: &Self::Shape,
        _rings: &[Ring],
    ) -> Result<WithoutRings<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("overlaps without thread rings"))
    }

    // Where an annotation's arrow meets its pick (mitcad#6677).

    /// The point of a selection nearest `to`, in its body's coordinates: on
    /// an edge between its ends, on a face within its boundary, on a body's
    /// faces (from inside it too), on a mesh's face or body on its triangles
    /// (mitcad#6849).
    fn nearest_point(
        &self,
        _selection: &Selection<'_, Self::Shape>,
        _to: Vec3,
    ) -> Result<Vec3, KernelError> {
        Err(KernelError::Unsupported("the nearest point of a selection"))
    }

    // Solids given face by face (mitcad#6787; `crate::exact_body`): a board
    // folded along a curved line, whose planes, cones and crease the model
    // works out.

    /// The solid the given faces enclose, each named by its name, its
    /// surfaces and curves kept as given: nothing is sewn, fitted or
    /// intersected. An error when an edge lies further than the tolerance
    /// from a vertex or a face of it, when the faces do not share every
    /// edge two by two, and when the solid is not valid.
    fn exact_body(
        &self,
        _spec: &crate::exact_body::ExactBodySpec,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("solids of given faces"))
    }

    // The ends of threads (mitcad#6703).

    /// The cones of `shape` on the axis of `cylinder`, their material on
    /// its side, that open away from it: a bore's countersink, a shaft's
    /// chamfer. The pieces of one cone count as one. Only the cylinder's
    /// axis, radius and side are read, not its length.
    fn end_cones(
        &self,
        _shape: &Self::Shape,
        _cylinder: &Cylinder,
    ) -> Result<Vec<EndCone>, KernelError> {
        Err(KernelError::Unsupported("cones at a cylinder's ends"))
    }

    /// How far the faces `faces` of `shape` reach along `axis`, from its
    /// origin: the lowest and the highest place of their edges; None when
    /// none of them is on it.
    fn faces_along(
        &self,
        _shape: &Self::Shape,
        _faces: &[FaceName],
        _axis: &Axis,
    ) -> Result<Option<[f64; 2]>, KernelError> {
        Err(KernelError::Unsupported("faces along an axis"))
    }

    // Curves taken to their nearest points on faces (mitcad#6977).

    /// The curve on the faces of `onto` ([`SectionPart`]: a whole body, or
    /// some of its faces) that the chain `source` (in order, each curve
    /// running along it) makes when each of its points goes to the faces'
    /// point nearest to it, along their normals: its pieces in model space,
    /// in order, each running as the source does. A piece ends where the
    /// curve turns at once (over an edge, at a corner of the source). An
    /// error in words where a point of the source has no nearest point along
    /// the normals (past the faces' free edges), where the nearest point
    /// jumps, where the curve folds back over itself, and where it all comes
    /// to one point. The shapes are left as they are.
    fn nearest_curves(
        &self,
        _source: &[crate::sweeps::PathCurve],
        _onto: &[SectionPart<'_, Self::Shape>],
    ) -> Result<Vec<Curve3>, KernelError> {
        Err(KernelError::Unsupported("curves projected normal to faces"))
    }

    // Rebuild Surface: faces with fewer control points (mitcad#6976;
    // `features/rebuild_surface.rs`).

    /// The surface body with its B-spline faces among `faces` (every face
    /// when none is named) fitted again within the tolerance
    /// ([`RebuildSpec`]), and what became of each face, its control points
    /// before and after and the largest deviation, measured between the two
    /// faces. Each keeps its edges and, along them, its tangent plane (G1)
    /// and its curvature across them (G2). Faces of other surface types stay
    /// as they are; the faces keep their names, and the body's faces are
    /// sewn again. Refused in words, with the places: a trimmed B-spline
    /// face, a chosen degree and spans that leave the tolerance or the
    /// edges' continuity, and no face that fewer control points will do for.
    fn rebuild_surface(
        &self,
        _body: &Self::Shape,
        _faces: &[FaceName],
        _spec: &RebuildSpec,
    ) -> Result<RebuiltSurface<Self::Shape>, KernelError> {
        Err(KernelError::Unsupported("rebuilt surfaces"))
    }

    // Silhouettes and isoclines of faces as model curves (mitcad#7003;
    // `features::silhouette_curve`).

    /// The curves on the faces `faces` of `shape` (every face of it when
    /// there are none) where their draft along `direction` (a unit vector
    /// in the shape's coordinates) is `angle` (radians, between -90 and 90
    /// degrees): where the normal out of the material has normal .
    /// direction = sin(angle), so that a positive angle is where a face
    /// narrows along the direction, as a positive draft leans it. At 0 they
    /// are the silhouettes, where the face turns away from the direction
    /// ([`Kernel::face_silhouettes`]' curves). They are clipped to their
    /// face, in model space, on the face within a micrometre, face by face
    /// in the order given; curves of neighbouring faces that meet at an edge
    /// are not joined, and an edge the curve runs along may come from both
    /// its faces. A face whose draft is the same everywhere (a plane, a cone
    /// about the direction) has none. A face that is not there and a search
    /// that fails on a face are errors. The shape is left as it is.
    fn isoclines(
        &self,
        _shape: &Self::Shape,
        _faces: &[FaceName],
        _direction: [f64; 3],
        _angle: f64,
    ) -> Result<Vec<Curve3>, KernelError> {
        Err(KernelError::Unsupported("silhouette curves"))
    }

    // Stopping between operations (mitcad#7196).

    /// Whether nobody wants the result of the evaluation running on this
    /// thread any more ([`Kernel::interruptible`]): one that makes hundreds
    /// of shapes, or works long without the kernel, asks between them and
    /// fails. Kernels whose operations do not stop never say so.
    fn stop_requested(&self) -> bool {
        false
    }

    // How deep two bodies go into each other: accepted overlaps
    // (mitcad#7242; `overlap_extent` in the model's leaves).

    /// For each point, its distance from the boundary of `a` and from that
    /// of `b`, mm, never negative ([`Kernel::boundary_distances`] of both; a
    /// mesh body's from its triangles, [`Kernel::nearest_point`]).
    fn distances_from_both(
        &self,
        a: &Self::Shape,
        b: &Self::Shape,
        points: &[Vec3],
    ) -> Result<Vec<[f64; 2]>, KernelError> {
        if points.is_empty() {
            return Ok(Vec::new());
        }
        let from = |shape: &Self::Shape| -> Result<Vec<f64>, KernelError> {
            let mut distances = self.boundary_distances(shape, points)?;
            for (distance, point) in distances.iter_mut().zip(points) {
                if !distance.is_finite() {
                    let nearest = self.nearest_point(&Selection { shape, name: None }, *point)?;
                    *distance = (0..3)
                        .map(|i| (nearest[i] - point[i]).powi(2))
                        .sum::<f64>()
                        .sqrt();
                }
            }
            Ok(distances)
        };
        Ok(from(a)?
            .into_iter()
            .zip(from(b)?)
            .map(<[f64; 2]>::from)
            .collect())
    }

    // Projected edges as the lines and circles they run on (mitcad#7442;
    // `features/sketch.rs`, `document/plane_geometry.rs`).

    /// What a sketch takes of the curves [`Kernel::curves_of`],
    /// [`Kernel::face_outline`] and [`Kernel::opening_curves`] give, each in
    /// order: a B-spline or an ellipse that runs on a line or a circle
    /// within 1e-6 mm is that line, circle or arc, as
    /// [`Kernel::edge_geometry`] reads an edge stored so (a sheet feature
    /// stores the rims and straight sides of the sheet it rebuilds as
    /// B-splines); an arc has the curve's ends. Every other curve comes back
    /// as it is.
    fn recognised_curves(&self, _curves: &[Curve3]) -> Result<Vec<Curve3>, KernelError> {
        Err(KernelError::Unsupported("recognized curves"))
    }

    // A body to cut with whose surfaces nothing else shares (mitcad#7449).

    /// The shape on surfaces and curves of its own: exact copies, the same
    /// geometry and names. What a body cuts to fit it has the body's own
    /// surfaces on the faces the cut made, and a boolean of two shapes that
    /// share a surface may take the curves of one's edges on it for the
    /// other's: a piece that is joined with the body or cut by it afterwards
    /// is cut by such a copy. The shape is left as it is.
    fn own_surfaces(&self, _shape: &Self::Shape) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("transforms"))
    }

    // A face set to a size (mitcad#7919; `features/face_dimension.rs`).

    /// Offsets the faces as [`Kernel::offset_faces`] does without the
    /// tangent chain, a cylinder's together with the faces on the same
    /// cylinder it is joined to (a bore's wall in two halves). The roundings
    /// they run smoothly into (round a flat face, along a bore's rim, at a
    /// boss's foot) stay roundings of their own radius: they are made again
    /// beside the moved faces. The faces keep their names. An error for a
    /// round face joined smoothly to faces that run along its axis (an
    /// edge's rounding, a slot's end), which keeps its axis only if those
    /// move too.
    fn offset_faces_keeping_rounds(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _faces: &[FaceName],
        _distance: f64,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported(
            "offset faces keeping the roundings beside them",
        ))
    }

    // Edges a fillet rounds as one (mitcad#7909; the MCP servers' tries of a
    // failed fillet's edges one at a time).

    /// Whether a constant fillet with a tangent chain of any one of `edges`
    /// is the fillet of them all: one chain ([`Kernel::tangent_chains`])
    /// holds them, and the geometry kernel's own contour runs through all of
    /// them from each. No rounding is built.
    fn one_fillet_contour(
        &self,
        _shape: &Self::Shape,
        _edges: &[EdgeName],
    ) -> Result<bool, KernelError> {
        Err(KernelError::Unsupported("tangent chains"))
    }

    // Walls on the exact faces (mitcad#8036; `print_analysis`).

    /// What measures the walls of a body on its exact faces where a mesh
    /// found them, for as many calls as are needed: the material's, or with
    /// `outside` the width of what is round the body (slots and gaps).
    fn wall_measure(
        &self,
        _shape: &Self::Shape,
        _outside: bool,
    ) -> Result<Box<dyn WallMeasure>, KernelError> {
        Err(KernelError::Unsupported("walls on the exact faces"))
    }

    // The radius of a rounding (mitcad#8202; `features/rounding_radius.rs`).

    /// The rounding the face is, by the body's geometry: a face of one radius
    /// between two faces it runs smoothly into along its sides, turning less
    /// than half round; None for any other face (a bore's wall, a slot's
    /// round end).
    fn rounding(
        &self,
        _body: &Self::Shape,
        _face: &FaceName,
    ) -> Result<Option<Rounding>, KernelError> {
        Err(KernelError::Unsupported("the radius of a rounding"))
    }

    /// The body with the roundings the faces belong to at the radius, the
    /// tangent chain of each with it: taken away and made again between the
    /// same faces, which stay, with the roundings that roll along them or meet
    /// them in a corner made again at their own radius. Every face keeps its
    /// name.
    fn set_rounding_radius(
        &self,
        _feature: FeatureUid,
        _body: &Self::Shape,
        _faces: &[FaceName],
        _radius: f64,
    ) -> Result<Self::Shape, KernelError> {
        Err(KernelError::Unsupported("the radius of a rounding"))
    }
}

/// What [`Kernel::rounding`] gives (mitcad#8202): the rounding's radius (mm),
/// and whether it is measured across a blend surface, which follows the
/// rolling ball within the kernel's approximation, instead of the surface's
/// own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rounding {
    pub radius: f64,
    pub measured: bool,
}

/// What holds one end of a curve on a face (mitcad#4145,
/// [`Kernel::curve_on_face_with_ends`]).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FaceCurveEnd {
    pub hold: FaceCurveHold,
    /// Tangent and Curvature: the way the curve runs at that end (its own
    /// direction there, any length).
    pub tangent: Vec3,
    /// Curvature: the curvature vector the curve takes there (towards the
    /// centre of curvature, as long as the curvature, 1/mm).
    pub curvature: Vec3,
}

/// How an end of a curve on a face is held (mitcad#4145): free (the fit
/// alone), at its point (G0), in its direction too (G1), and its
/// curvature too (G2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FaceCurveHold {
    #[default]
    Free,
    Point,
    Tangent,
    Curvature,
}

/// A corner's setback (mitcad#3952): the vertex and how far from it the
/// roundings or bevels stop, millimetres; asked for at a listed vertex
/// ([`Kernel::fillet_with_setbacks`]) or worked out
/// ([`Kernel::fillet_setback_corners`]). Written `{"vertex": "V{…}",
/// "distance": 4.5}`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CornerSetback {
    pub vertex: VertexName,
    pub distance: f64,
}

/// A face's class about a plane ([`Kernel::symmetry_faces`], mitcad#3867).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymmetryClass {
    /// Every point's mirror image lies within the tolerance of the body.
    Symmetric,
    /// Some do and some do not.
    Asymmetric,
    /// None does.
    Unique,
}

impl SymmetryClass {
    /// The class in the answers' words.
    pub fn name(self) -> &'static str {
        match self {
            Self::Symmetric => "symmetric",
            Self::Asymmetric => "asymmetric",
            Self::Unique => "unique",
        }
    }
}

/// A face and its class ([`Kernel::symmetry_faces`], mitcad#3867).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaceSymmetry {
    /// The face's index in the order [`Kernel::faces`] lists the faces.
    pub face: usize,
    pub class: SymmetryClass,
}

/// What [`Kernel::symmetric_plane`] found (mitcad#6117).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SymmetricPlane {
    /// The index of the first plane every face is symmetric about.
    pub plane: Option<usize>,
    /// Whether it decided about at least one plane.
    pub tested: bool,
    /// Whether its limit of work left it open about a plane it did not
    /// pass over for another reason.
    pub ran_out: bool,
}

/// What [`Kernel::midsurface`] made (mitcad#2643): the surface body, its
/// patches in a geometric order, the faces of the solid left out (faces
/// the search found no opposite face for, not the narrow faces along a
/// wall's edges or where walls meet; or the faces of picked pairs that are
/// no wall) and how many picked pairs are no wall.
#[derive(Debug, Clone, PartialEq)]
pub struct Midsurface<S> {
    pub shape: S,
    pub patches: Vec<MidsurfacePatch>,
    pub unmatched: Vec<String>,
    pub unmatched_pairs: usize,
}

/// One patch of a mid-surface (mitcad#2643): the surface halfway between a
/// wall's opposite faces. `face` names its faces (`#k` on each piece where
/// there are several); `first` are the wall's faces on the side its normal
/// points to, `second` those on the other. The thickness is measured along
/// the patch's normal between the two sides where they face each other:
/// `thickness` its mean, `min_thickness` and `max_thickness` its least and
/// greatest (different for a tapered wall only); `area` the patch's own
/// (mm²).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MidsurfacePatch {
    pub face: String,
    pub first: Vec<String>,
    pub second: Vec<String>,
    pub thickness: f64,
    pub min_thickness: f64,
    pub max_thickness: f64,
    pub area: f64,
}

/// A face's largest curvature ([`Kernel::face_curvatures`], mitcad#2518).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceCurvature {
    /// The face's index in the order [`Kernel::faces`] lists the faces.
    pub face: usize,
    /// The largest magnitude of a principal curvature found on the face,
    /// 1/mm; 0 for a face that does not bend.
    pub curvature: f64,
    /// Where it is (a point of the face for one that does not bend), mm.
    pub at: [f64; 3],
}

/// [`Kernel::shape_unpacker`]: `unpack` makes a shape of
/// [`Kernel::shape_bytes`] as [`Kernel::shape_from_bytes`] does, on any
/// thread; `stand_in` makes a shape that nothing reads, which a body state
/// holds until the shape is made.
pub struct ShapeUnpacker<S> {
    pub unpack: fn(&[u8]) -> Result<S, KernelError>,
    pub stand_in: fn() -> S,
}

impl<S> Clone for ShapeUnpacker<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for ShapeUnpacker<S> {}

/// A conical face ([`Kernel::face_cone`], mitcad#473).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConeFace {
    pub apex: [f64; 3],
    /// From the apex along the axis, where the radius grows (a unit vector).
    pub axis: [f64; 3],
    /// Radians, between 0 and π/2.
    pub half_angle: f64,
    /// The material lies outside the cone (a countersink's wall).
    pub internal: bool,
}

/// An installed font's file ([`Kernel::font_source`], mitcad#473).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontSource {
    /// The installed family's name.
    pub family: String,
    pub path: String,
    /// The face in a collection.
    pub index: u32,
    /// The style asked for is made by slanting an upright face.
    pub synthetic_italic: bool,
}

/// Input of [`Kernel::rim_band`] (mitcad#459). The face `face` of `body`
/// must be planar. The band follows its outer loop (`outside`) or its
/// largest opening: an inner loop with no material over the face just
/// inside it (the cavity under a shelled body's rim, not the foot of a
/// boss standing on the face); a face without an opening, or with two
/// openings alike in size (the second more than half the largest's area),
/// is refused. In the face's plane the band runs
/// from the loop `width` into the face to `free` beyond the loop, away
/// from the face (0: on the loop), with sharp corners where the offset
/// loops' edges meet; along the outward normal from `start` to `end`
/// (offsets from the face's plane, `start < end`). Faces are named
/// `<feature>:band_side(<edge>)` along the offset into the face and
/// `<feature>:band_edge(<edge>)` along the loop (`<edge>` the face's edge
/// they follow, or its number in the loop when it has no name),
/// `<feature>:band_top` at `end` and `<feature>:band_bottom` at `start`; a
/// wall the offset made of no edge of the loop is `<feature>:band_wall(<k>)`.
///
/// Its two walls (mitcad#2511): the one along the loop (`band_edge`) rises
/// along the face's normal unless `tangent`: then each of its points lies
/// on the line through the loop's point that continues the face beside the
/// loop there (the body's other face at that edge) along its tangent, at
/// right angles to the edge, so that the wall goes on from that face
/// without a crease (`free` is measured in the plane at each height from
/// where that line passes). The other wall (`band_side`) leans by
/// `side_taper` (radians): at a height `z` along the outward normal it lies
/// `width - z tan(side_taper)` into the face from the loop's point at the
/// face, so that a positive lean narrows the band as it rises (a lip's
/// draft) and a negative one as it goes down (a groove's). With neither
/// (`tangent` false, `side_taper` 0) the band is the straight one above.
/// The band must not close: where its walls would meet (a lean or a face
/// beside it that slopes into the band) the band is refused, the rim face
/// painted.
#[derive(Debug, Clone, Copy)]
pub struct RimBandSpec<'a, S> {
    pub feature: FeatureUid,
    pub body: &'a S,
    pub face: &'a FaceName,
    pub outside: bool,
    pub width: f64,
    pub free: f64,
    pub start: f64,
    pub end: f64,
    pub tangent: bool,
    pub side_taper: f64,
}

/// Two bodies, each placed by a rigid transform from its own coordinates
/// into common ones ([`Kernel::overlap_volumes`]).
#[derive(Debug, Clone, Copy)]
pub struct PlacedPair<'a, S> {
    pub a: &'a S,
    pub a_placement: Transform,
    pub b: &'a S,
    pub b_placement: Transform,
}

/// A curve where a plane cuts faces ([`Kernel::section_curves`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SectionCurve {
    pub curve: Curve3,
    /// The faces it lies on, by their names (unnamed faces left out), in
    /// the order of its pieces.
    pub faces: Vec<FaceName>,
}

/// How a tool lies against a body ([`Kernel::tool_contacts`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolContact {
    /// Farther from the body than Join's contact distance.
    Apart,
    /// Touching or overlapping it, its inside outside the body (a profile
    /// on a face of the body extruded away from it).
    Touches,
    /// The inside of a solid of the tool lies inside the body (extruded
    /// into it).
    Inside,
}

/// The material features added to and removed from a body
/// ([`Kernel::feature_changes`]).
#[derive(Debug, Clone)]
pub struct FeatureChanges<S> {
    pub added: Vec<AddedMaterial<S>>,
    pub removed: Vec<S>,
}

/// Material features added: the solid and its seam, the planar faces of
/// the solid that lie on faces of the body it stands on (None when there
/// are none).
#[derive(Debug, Clone)]
pub struct AddedMaterial<S> {
    pub solid: S,
    pub seam: Option<S>,
}

/// What [`Kernel::indexed_element`] counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementKind {
    Face,
    Edge,
    Vertex,
}

/// A face, edge or vertex by its index (see [`Kernel::indexed_element`]).
#[derive(Debug, Clone, PartialEq)]
pub struct IndexedElement {
    pub name: Option<String>,
    pub curves: Vec<Curve3>,
}

/// Points inside a named face (see [`Kernel::face_points`]).
#[derive(Debug, Clone, PartialEq)]
pub struct FacePoints {
    /// Its first name.
    pub name: String,
    pub points: Vec<[f64; 3]>,
}

/// A face an operation made or changed (see [`Kernel::new_faces`]).
#[derive(Debug, Clone, PartialEq)]
pub struct NewFace {
    /// mm².
    pub area: f64,
    /// Points inside it, spread over it; none for a face too thin for the
    /// grid.
    pub points: Vec<[f64; 3]>,
}

/// Input of [`Kernel::font_glyphs`]: a font family (empty for the bundled
/// default font), its style and the characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontRequest<'a> {
    pub family: &'a str,
    pub bold: bool,
    pub italic: bool,
    pub text: &'a str,
}

/// The outlines of a text's characters in em units (the font size is 1),
/// one glyph per character of the request (`char`s, newlines included).
/// A font that is not installed falls back to the bundled one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FontGlyphs {
    /// The family the outlines come from.
    pub family: String,
    /// True when the requested family was not found.
    pub fallback: bool,
    /// Above the baseline (positive) and below it (negative).
    pub ascender: f64,
    pub descender: f64,
    /// The height of the capital letters above the baseline; 0 when the
    /// kernel does not say (see `SketchEdit::text_outlines`).
    pub cap_height: f64,
    /// From one baseline to the next.
    pub line_spacing: f64,
    pub glyphs: Vec<Glyph>,
}

/// One character's outline: closed contours of Bézier pieces (two control
/// points for a line, three or four for a quadratic or cubic curve), each
/// piece starting where the one before it ends, with the pen at the origin
/// on the baseline and y up.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Glyph {
    /// Where the pen goes next: the glyph's advance, kerning with the next
    /// character included.
    pub advance: f64,
    pub contours: Vec<Vec<Vec<[f64; 2]>>>,
}

/// A curve in model space, for projection into sketches. In JSON (the
/// sources of assembly projections, mitcad#3496) a one-key object named
/// after its kind: `{"line": {"start": …, "end": …}}`, `{"point": […]}`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Curve3 {
    Point([f64; 3]),
    Line {
        start: [f64; 3],
        end: [f64; 3],
    },
    /// A circle (`major == minor`) or an ellipse: `center + major cos t
    /// x_axis + minor sin t (normal × x_axis)` for t from `start` to `end`
    /// (the whole curve when `closed`).
    Conic {
        center: [f64; 3],
        normal: [f64; 3],
        x_axis: [f64; 3],
        major: f64,
        minor: f64,
        start: f64,
        end: f64,
        closed: bool,
    },
    /// A B-spline with its full knot vector (`poles.len() + degree + 1`
    /// knots); empty weights for a non-rational one.
    BSpline {
        degree: u32,
        poles: Vec<[f64; 3]>,
        weights: Vec<f64>,
        knots: Vec<f64>,
    },
    /// A helix (a helical path, mitcad#385): `center + radius (cos t x_axis
    /// + sin t (axis × x_axis)) + pitch t / 2π axis` for t from `start` to
    /// `end` (`start < end`; a unit `axis`, `x_axis` at right angles to
    /// it). `pitch` is the rise per turn, negative for a left-handed helix.
    Helix {
        center: [f64; 3],
        axis: [f64; 3],
        x_axis: [f64; 3],
        radius: f64,
        pitch: f64,
        start: f64,
        end: f64,
    },
}

/// Input of [`Kernel::extrude`]: the regions swept along `direction` (a unit
/// vector) from `start` to `end` (offsets along it from the sketch plane,
/// `start < end`), named after `feature`.
#[derive(Debug, Clone, Copy)]
pub struct ExtrudeSpec<'a> {
    pub feature: FeatureUid,
    pub frame: SketchFrame,
    pub regions: &'a [ProfileRegion],
    pub direction: [f64; 3],
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BooleanOp {
    Join,
    Cut,
    Intersect,
}

/// Result of [`Kernel::boolean`]. `touched[i]` tells whether target i took
/// part; an untouched target is unchanged and has no piece, and a touched
/// target without a piece was removed. Join fuses the tool with every
/// target it touches; a tool solid touching nothing is a piece without
/// sources. Cut and Intersect may split a target into several pieces. An
/// Intersect touches a target lying wholly inside the tool: its one piece
/// is the target, with its names (mitcad#1534).
#[derive(Debug, Clone)]
pub struct BooleanOutput<S> {
    pub pieces: Vec<BooleanPiece<S>>,
    pub touched: Vec<bool>,
}

/// A solid of a boolean result and the targets (indices) whose material it
/// contains, in increasing order. Pieces are in geometric order.
#[derive(Debug, Clone)]
pub struct BooleanPiece<S> {
    pub shape: S,
    pub sources: Vec<usize>,
}

/// Chamfer sizes, millimetres and radians. Two distances and distance-angle
/// measure the first distance (and the angle, from that face) on the
/// reference face of each edge (see [`Chamfer`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChamferSize {
    EqualDistance { distance: f64 },
    TwoDistances { distance1: f64, distance2: f64 },
    DistanceAngle { distance: f64, angle: f64 },
}

/// A chamfer edge set: the named edges and every edge of the named faces.
/// The first distance is measured on the edge's face that matches
/// `reference`, or without one on the first face of the edge's name;
/// `flip` takes the other face. Without `tangent_chain`, an edge whose
/// tangent chain reaches an unselected edge is unsupported.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chamfer<'a> {
    pub edges: &'a [EdgeName],
    pub faces: &'a [FaceName],
    pub size: ChamferSize,
    pub reference: Option<&'a FaceName>,
    pub flip: bool,
    pub tangent_chain: bool,
}

/// The corner type where three or more chamfered edges meet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChamferCorner {
    /// The geometry kernel's own patch.
    #[default]
    Chamfer,
    /// The bevels continued until they meet.
    Miter,
    /// A smooth patch tangent to the bevels and the faces.
    Blend,
}

// Inputs of the F2 operations (fillet sets, shell, draft, face operations,
// split).

/// Which edges of its picked faces a fillet set rounds (mitcad#8064): worked
/// out by the kernel on every build, so that an edit upstream changes them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceTopology {
    /// Every edge.
    #[default]
    Both,
    /// The outside (convex) edges.
    Rounded,
    /// The inside (concave) edges.
    Fillet,
}

/// A fillet edge set: the named edges and every edge of the named faces, or
/// of those only the ones `topology` chooses. A variable size of faces with
/// a start vertex tapers along the faces from that corner to their far end.
/// `curvature` asks for curvature continuous (G2) cross-sections, shaped
/// by `weight` (the tangency weight, 0.1 to 2): MitCad's quintic, or with
/// `two_span` (mitcad#3878) two quartic spans, the shape of the G2
/// roundings stored in `.f3d` designs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FilletSet<'a> {
    pub edges: &'a [EdgeName],
    pub faces: &'a [FaceName],
    pub topology: FaceTopology,
    pub size: FilletSize<'a>,
    pub tangent_chain: bool,
    pub curvature: bool,
    pub weight: f64,
    pub two_span: bool,
}

/// Millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FilletSize<'a> {
    Constant {
        radius: f64,
    },
    /// The width across the rounding.
    ChordLength {
        length: f64,
    },
    /// From `start` at `start_vertex` (or at the kernel's start of the
    /// chain) to `end` at the other end of the chain, through the `mid`
    /// radii (relative position along the chain from the start, radius),
    /// smoothly: level at both ends, or with `natural` (mitcad#3687) along
    /// an open chain the natural cubic spline of the radii by arc length
    /// (no bend at the ends; straight without mid radii). Round a closed
    /// chain the law is periodic either way.
    Variable {
        start: f64,
        end: f64,
        start_vertex: Option<&'a VertexName>,
        mid: &'a [(f64, f64)],
        natural: bool,
    },
    /// `distance1` from the edge on its face that matches `reference` (or
    /// on the first face of the edge's name), `distance2` on the other;
    /// `flip` swaps the faces.
    Asymmetric {
        distance1: f64,
        distance2: f64,
        reference: Option<&'a FaceName>,
        flip: bool,
    },
    /// The radius a clamped B-spline of the position along the chain
    /// (mitcad#464): 0 at `start_vertex` (or at the kernel's start of the
    /// chain), 1 at its other end, by arc length; `knots` its full knot
    /// vector and `radii` its control radii (degree `knots.len() -
    /// radii.len() - 1`, 1 to 3).
    Spline {
        start_vertex: Option<&'a VertexName>,
        knots: &'a [f64],
        radii: &'a [f64],
    },
    /// A full round (mitcad#2279): the set's edges are the two edges (or
    /// tangent chains) of one face, the middle face; the kernel works out
    /// on every build the radius of the circle that touches both side
    /// faces and the middle face, rounds both chains with it and takes the
    /// middle face away (its names go onto the rounding). Refused in words
    /// where the edges are not two chains of one face, the radius would
    /// change along them, or no such circle touches the middle face
    /// between its edges.
    FullRound,
}

/// Removed faces (none: a closed void) and the wall thickness inside and
/// outside the surface; `rounded` rounds the outer corners. `own` are the
/// faces whose wall has a thickness of its own (mitcad#2443); the rest
/// keep `inside` and `outside`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShellSpec<'a> {
    pub faces: &'a [FaceName],
    pub inside: f64,
    pub outside: f64,
    pub tangent_chain: bool,
    pub rounded: bool,
    pub own: &'a [ShellFace],
}

/// A face whose shell wall has a thickness of its own (mitcad#2443):
/// `inside` and `outside` in place of the shell's, each greater than zero
/// exactly where the shell's is. The kernel offsets faces that meet
/// smoothly as one (and, rounded, the faces a rounding joins where it
/// cannot run from one thickness to the other, mitcad#2488): with the
/// tangent chain the faces tangent to one take its thickness, and a face
/// joined so to one of another thickness is refused, both painted.
#[derive(Debug, Clone, PartialEq)]
pub struct ShellFace {
    pub face: FaceName,
    pub inside: f64,
    pub outside: f64,
}

/// Faces tilted by `angle` (radians) about their intersection with the
/// fixed plane. The pull direction is the plane's normal, or from a face of
/// a body into its material, reversed by `flip`; a positive angle removes
/// material on the pull side. With `angle2` the faces split at the plane and
/// the other side tilts by `angle2` against the pull direction. With
/// `fixed_edges` (one straight edge per face, in the faces' order,
/// mitcad#2834) each face turns about its own fixed edge instead, the plane
/// giving only the pull direction; empty: about the plane. With
/// `parting_edges` (a parting line, curved and non-planar edges too,
/// mitcad#4618) the faces are drafted from the parting line instead: each
/// face is replaced by the surface through its parting edges whose rulings
/// make `angle` with the pull direction, trimmed by its neighbours; `faces`
/// empty, the faces at the parting line on its pull side are drafted, or
/// with `other_side` those on its other side. The plane, or `pull` where
/// given, gives only the pull direction (no `fixed_edges`). With
/// `tangent_chain` the parting line runs on along the edges that continue
/// it smoothly, the faces given or not (mitcad#4819). With `angle2`
/// (mitcad#4819) the faces on both sides are drafted: those on the pull
/// side by `angle` along the pull direction, those on the other side by
/// `angle2` against it; `faces` empty, the faces on both sides of each
/// edge, given, each on the side it lies on (`other_side` unused).
/// `pull` (mitcad#4619), a unit vector, is the pull direction apart from
/// the plane (before `flip`); the faces still turn about the plane or their
/// fixed edges, or are drafted from their parting line. None: the plane's.
/// With `move_parting_line` (mitcad#5972; about the plane only, no fixed
/// edges, no parting line) the faces of each side turn about the plane
/// parallel to the fixed plane through their farthest point along that
/// side's pull direction instead: they keep their size at that far end and
/// lean out towards the fixed plane. Where the two sides grow by different
/// amounts they meet at the fixed plane with a step face lying in it,
/// `<feature>:step`.
pub struct DraftSpec<'a, S> {
    pub faces: &'a [FaceName],
    pub plane: ToolInput<'a, S>,
    pub angle: f64,
    pub angle2: Option<f64>,
    pub flip: bool,
    pub tangent_chain: bool,
    pub fixed_edges: &'a [EdgeName],
    pub parting_edges: &'a [EdgeName],
    pub other_side: bool,
    pub pull: Option<[f64; 3]>,
    pub move_parting_line: bool,
}

/// What a face operation works against.
pub enum ToolInput<'a, S> {
    /// A plane through `origin`; `normal` is a unit vector.
    Plane {
        origin: [f64; 3],
        normal: [f64; 3],
    },
    /// A face (all pieces of a split face) of a body.
    Face {
        shape: &'a S,
        face: &'a FaceName,
    },
    Body {
        shape: &'a S,
    },
    /// The curves of the sketch regions swept both ways along `direction`.
    Curves {
        frame: SketchFrame,
        regions: &'a [ProfileRegion],
        curves: &'a [EntityUid],
        direction: [f64; 3],
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct FaceInfo {
    /// Sorted; empty for an unnamed face.
    pub names: Vec<String>,
    /// `plane`, `cylinder`, `cone`, `sphere`, `torus`, `bspline`, ...
    pub surface: String,
    pub area: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EdgeInfo {
    pub name: Option<String>,
    /// `line`, `circle`, `ellipse`, `bspline`, ...
    pub curve: String,
    pub length: f64,
}

/// The middle of a named edge (see [`Kernel::edge_middles`]).
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeMiddle {
    pub name: String,
    pub point: [f64; 3],
    /// The unit tangent there.
    pub tangent: [f64; 3],
    pub length: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MassProperties {
    pub volume: f64,
    pub area: f64,
    pub center: [f64; 3],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundingBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl BoundingBox {
    pub fn corners(&self) -> impl Iterator<Item = [f64; 3]> + '_ {
        (0..8).map(|i| {
            std::array::from_fn(|axis| {
                if i & (1 << axis) == 0 {
                    self.min[axis]
                } else {
                    self.max[axis]
                }
            })
        })
    }

    pub fn overlaps(&self, other: &BoundingBox, tolerance: f64) -> bool {
        (0..3).all(|i| {
            self.min[i] <= other.max[i] + tolerance && other.min[i] <= self.max[i] + tolerance
        })
    }

    pub fn union(&self, other: &BoundingBox) -> BoundingBox {
        BoundingBox {
            min: std::array::from_fn(|i| self.min[i].min(other.min[i])),
            max: std::array::from_fn(|i| self.max[i].max(other.max[i])),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KernelError {
    /// The operation failed; the message is for the user.
    Failed(String),
    /// The kernel does not implement this operation.
    Unsupported(&'static str),
}

impl KernelError {
    /// What the message of an operation that ran out of memory says
    /// (mitcad#80): the geometry kernel turns an allocation that fails into
    /// an error "<operation>: out of memory", and the .f3d import then
    /// tries no more definitions.
    pub const OUT_OF_MEMORY: &'static str = "out of memory";

    pub fn failed(message: impl Into<String>) -> Self {
        Self::Failed(message.into())
    }

    /// Whether an error's message (of a kernel operation, or of a feature
    /// one failed) says the operation ran out of memory.
    pub fn is_out_of_memory(message: &str) -> bool {
        message.contains(Self::OUT_OF_MEMORY)
    }

    /// The geometry kernel's refusal of a taper that closes the whole
    /// profile before the end of the extrusion (mitcad#1851;
    /// geometry/src/taper_events.cpp). The geometry's own messages are no
    /// model message templates (docs/translations.md): this one, and the
    /// two below, are listed here so that the application translates them.
    pub const TAPER_CLOSES_PROFILE: &'static str = "the taper closes the whole profile before the end of the extrusion; make the angle or the distance smaller";

    /// The geometry kernel's message of a taper that closes part of the
    /// profile on its way where it could not build that (a wrapped
    /// emboss's taper, mitcad#1854; geometry/src/taper_events.cpp).
    pub const TAPER_CLOSES_PART: &'static str = "the taper closes part of the profile on its way, and the geometry kernel could not build that; make the angle smaller";

    /// The geometry kernel's refusal of a wrapped emboss's narrowing taper
    /// that closes the whole profile before the emboss reaches its depth
    /// (mitcad#3868; geometry/src/taper_events.cpp), naming the Emboss
    /// panel's fields to change.
    pub const TAPER_CLOSES_EMBOSS: &'static str = "the taper closes the whole profile before the emboss reaches its Depth; make the Depth smaller or the Taper Angle closer to zero";

    /// The geometry kernel's refusals of walls leaned one by one (Taper
    /// Edges, mitcad#3910; geometry/src/wall_taper.cpp): a picked edge
    /// whose wall only the taper of all edges leans, a draft that fails,
    /// and leaned walls that cross the straight ones beside them.
    pub const TAPER_EDGES_NOT_DRAFTABLE: &'static str = "a selected taper edge is an ellipse or a spline, whose wall only the taper of all edges leans; select lines, arcs and circles, or set Taper Edges to All Edges";
    pub const TAPER_EDGES_NOT_LEANED: &'static str = "the walls of the selected taper edges could not be leaned by their angles; make the angles smaller";
    pub const TAPER_EDGES_CROSSING: &'static str = "the leaned walls of the selected taper edges cross the walls beside them before the end of the extrusion; make the angles or the distance smaller";

    /// The geometry kernel's refusals of a tapered surface extrusion of
    /// curves (mitcad#6980; geometry/src/leaning_sheet.cpp): a wall that
    /// folds, walls that cross, a curve along the direction, a corner that
    /// turns back or whose curves leave one level, and what it cannot build.
    pub const SHEET_TAPER_FOLDS: &'static str = "a leaning wall folds: its curve bends too tightly or is too short for the taper; make the angle or the distance smaller, or lean the wall the other way";
    pub const SHEET_TAPER_CROSSES: &'static str = "the leaning walls cross each other before the end of the extrusion; make the angle or the distance smaller";
    pub const SHEET_TAPER_NO_SIDE: &'static str = "a curve runs along the extrusion's direction, where a taper has no side to lean its wall to; choose another direction or set the taper to 0";
    pub const SHEET_TAPER_TURNS_BACK: &'static str = "the curves turn back on themselves at a corner, where leaning walls do not meet; set the taper to 0 or change the curves";
    pub const SHEET_TAPER_OUT_OF_LEVEL: &'static str = "curves that rise or fall along the extrusion's direction meet at a corner, where their leaning walls end at different points; round the corner, or extrude each curve by itself";
    pub const SHEET_TAPER_NOT_BUILT: &'static str =
        "the leaning walls could not be built from the curves; make the angle smaller";

    /// The geometry kernel's message of a taper it could not lean
    /// (geometry/src/sweep.cpp taper_failure, mitcad#1851): the angle in
    /// degrees and the extrusion's length in millimetres as it writes them.
    pub fn taper_not_leaned(degrees: &str, length: &str) -> String {
        format!(
            "the taper failed: the geometry kernel could not lean the profile's walls by {degrees} degrees over {length} mm"
        )
    }

    /// The geometry kernel's message of a taper whose profile changes its
    /// shape within the extrusion where it could not build that (walls
    /// meeting or vanishing; sweep.cpp taper_failure, mitcad#1851).
    pub fn taper_not_resolved(degrees: &str, at: &str, length: &str) -> String {
        format!(
            "the taper failed: leaning by {degrees} degrees changes the profile's shape {at} mm from the sketch plane, before the extrusion's end {length} mm from it, and the geometry kernel could not build that"
        )
    }

    /// The geometry kernel's refusals of an inward profile offset that
    /// grows a hole until it reaches the outline (mitcad#4079;
    /// geometry/src/profile_offset.cpp, `detail::offset_area`): of a sketch
    /// profile and of a body face, without the size where it starts when
    /// that cannot be told. Listed here so that the application translates
    /// them; the texts must stay as the geometry writes them.
    pub const PROFILE_OFFSET_HOLE_REACHES_PROFILE: &'static str = "the inward profile offset makes a hole reach the profile's outline, which would open up or split the profile: use a smaller offset";
    pub const PROFILE_OFFSET_HOLE_REACHES_FACE: &'static str = "the inward profile offset makes a hole reach the face's outline, which would open up or split the face: use a smaller offset";

    /// The geometry kernel's refusals of [`Kernel::flatten_faces`]
    /// (mitcad#6260; geometry/src/flatten.cpp), as it writes them, listed
    /// here so that the application translates them.
    pub const FLATTEN_TWO_WAYS: &'static str = "this face is curved two ways and cannot be laid flat: pick a flat, cylindrical or conical face of a body";
    pub const FLATTEN_NO_CONE: &'static str = "this face is curved, but not as a cylinder or a cone is, so it cannot be laid flat: pick a flat, cylindrical or conical face of a body";
    pub const FLATTEN_NOT_FOLLOWED: &'static str = "this face cannot be laid flat, because its edges cannot be laid flat with it: leave the face out";
    pub const FLATTEN_NOT_JOINED: &'static str = "the faces are not joined: pick faces that share edges, and leave each face joined to the others by an edge that is no Cut Edge";
    pub const FLATTEN_DOES_NOT_CLOSE: &'static str = "the faces cannot all stay joined when they are laid flat: add the edges shown to Cut Edges";
    pub const FLATTEN_OVERLAP: &'static str = "two of the faces would lie over each other when they are laid flat: add an edge between them to Cut Edges";
    pub const FLATTEN_SEAM_ELSEWHERE: &'static str = "the seam point is on none of the picked cylindrical and conical faces that close round their axis: pick a point on the edge of such a face";
    pub const FLATTEN_SEAM_AT_APEX: &'static str = "the seam point is the tip of the cone, where every line of the face ends: pick a point on the cone's base edge";
    pub const FLATTEN_FALLS_APART: &'static str =
        "the cut through the seam point would take a piece off the face: pick another seam point";

    /// The geometry kernel's refusals of [`Kernel::rebuild_surface`]
    /// (mitcad#6976; geometry/src/rebuild_surface.cpp), as it writes them,
    /// listed here so that the application translates them.
    pub const REBUILD_SURFACE_TRIMMED: &'static str = "this face is trimmed, and only a face bounded by the four sides of its own surface can be rebuilt: pick another face";
    pub const REBUILD_SURFACE_NONE_WITHIN: &'static str = "no face with fewer control points stays within the tolerance and keeps the edges: use a larger tolerance or a lower Edge Continuity";
    pub const REBUILD_SURFACE_CHOSEN_OFF: &'static str = "a face with this degree and these spans does not stay within the tolerance: use more spans or a larger tolerance";
    pub const REBUILD_SURFACE_CHOSEN_EDGES: &'static str = "a face with this degree and these spans does not keep its edges as Edge Continuity asks: use more spans, a higher degree or a lower Edge Continuity";

    /// The geometry kernel's refusal of an inward profile offset of a
    /// sketch profile whose grown hole reaches the outline from `size` mm
    /// on (mitcad#4079), the size as the geometry writes it.
    pub fn profile_offset_hole_reaches_profile_from(size: &str) -> String {
        format!(
            "the inward profile offset makes a hole reach the profile's outline from {size} mm on, which would open up or split the profile: use a smaller offset"
        )
    }

    /// The same refusal of a body face's profile offset (mitcad#4079).
    pub fn profile_offset_hole_reaches_face_from(size: &str) -> String {
        format!(
            "the inward profile offset makes a hole reach the face's outline from {size} mm on, which would open up or split the face: use a smaller offset"
        )
    }

    /// The words in the detail of a union that lost material before the
    /// inputs it lost (mitcad#4219; geometry/src/union_groups.hpp
    /// `kLostInputs`, the same words): their indices among the shapes
    /// given to [`Kernel::unite`], counted from 0, separated by ", ".
    pub const UNION_LOST_INPUTS: &'static str = "inputs it lost: ";

    /// The inputs a union lost, by their indices among the shapes it was
    /// given, as its error lists them ([`Self::UNION_LOST_INPUTS`]); empty
    /// where it names none. `text` is the error's detail or its whole text
    /// (the message with its `[placed: …]` line).
    pub fn union_lost_inputs(text: &str) -> Vec<usize> {
        Self::listed_inputs(text, Self::UNION_LOST_INPUTS)
    }

    /// The words in the detail of a union that could not be made before
    /// the inputs it could not join to each other (mitcad#6829;
    /// geometry/src/union_groups.hpp `kUnjoinedInputs`, the same words),
    /// listed as those after [`Self::UNION_LOST_INPUTS`].
    pub const UNION_UNJOINED_INPUTS: &'static str = "inputs it could not join: ";

    /// The inputs a union could not join to each other, by their indices
    /// among the shapes it was given, as its error lists them
    /// ([`Self::UNION_UNJOINED_INPUTS`]); empty where it names none.
    pub fn union_unjoined_inputs(text: &str) -> Vec<usize> {
        Self::listed_inputs(text, Self::UNION_UNJOINED_INPUTS)
    }

    /// The indices a union's error lists after `words`.
    fn listed_inputs(text: &str, words: &str) -> Vec<usize> {
        let Some(at) = text.rfind(words) else {
            return Vec::new();
        };
        let rest = &text[at + words.len()..];
        let end = rest
            .find(|c: char| !(c.is_ascii_digit() || c == ',' || c == ' '))
            .unwrap_or(rest.len());
        rest[..end]
            .split(',')
            .filter_map(|item| item.trim().parse().ok())
            .collect()
    }

    /// The geometry kernel's refusal of a stitch of several bodies none of
    /// which it sewed to another (mitcad#4246; geometry/src/surfaces.cpp
    /// `kNothingSewn`, the same text) while a solid, which has no open
    /// edges, is among them. Listed here so
    /// that the application translates it; [`Kernel::stitch`] gives it.
    pub const STITCH_NOTHING_SEWN: &'static str =
        "the bodies share no open edges to sew; to join solids use Combine";

    /// The geometry kernel's refusals of a sweep's Taper Angle
    /// (mitcad#4681; geometry/src/path_sweep.cpp, the same texts): with the
    /// Parallel orientation, round a corner where the path turns back, runs
    /// between corners it could not join, and a taper that closes the
    /// profile where how far along the path cannot be told. Listed here so
    /// that the application translates them.
    pub const SWEEP_TAPER_PARALLEL: &'static str = "a Taper Angle is not taken with the Parallel orientation, which keeps the profile's direction along the path: set Orientation to Perpendicular or the Taper Angle to 0";
    pub const SWEEP_TAPER_TURNS_BACK: &'static str =
        "the Taper Angle cannot be carried round a corner where the path turns back on itself";
    pub const SWEEP_TAPER_RUNS_NOT_JOINED: &'static str = "the Taper Angle could not be carried round the corners of the path: the swept runs between them could not be joined";
    pub const SWEEP_TAPER_CLOSES: &'static str = "the Taper Angle closes the profile, or a part of it, before the end of the sweep; make the Taper Angle closer to zero or the path shorter";

    /// The geometry kernel's refusal of a Taper Angle of a surface sweep's
    /// open curves (mitcad#6975; geometry/src/path_sweep.cpp, the same
    /// text) with no side to lean to. Listed here so that the application
    /// translates it.
    pub const SWEEP_TAPER_NO_SIDE: &'static str = "the Taper Angle has no side to lean the open curves to: they run straight through the path; move them beside the path or sweep a closed profile";

    /// The geometry kernel's refusal of a sweep's narrowing Taper Angle
    /// that closes the profile (or a part of it) `at` mm along the path
    /// from the profile (mitcad#4681), the length as the geometry writes it.
    pub fn sweep_taper_closes_at(at: &str) -> String {
        format!(
            "the narrowing Taper Angle closes the profile, or a part of it, {at} mm along the path from it, before the end of the sweep; make the Taper Angle closer to zero or the path shorter"
        )
    }

    /// The same of a widening Taper Angle, which closes a hole or a notch
    /// of the profile (mitcad#4681).
    pub fn sweep_taper_closes_hole_at(at: &str) -> String {
        format!(
            "the widening Taper Angle closes a hole or a notch of the profile {at} mm along the path from it, before the end of the sweep; make the Taper Angle closer to zero or the path shorter"
        )
    }

    /// The geometry kernel's refusals of a sweep that varies its profile
    /// round a whole closed path (mitcad#8102; geometry/src/path_sweep.cpp,
    /// the same texts): a taper, end scale or guide rail; and a twist where
    /// the path has a corner at the profile. Listed here so that the
    /// application translates them.
    pub const SWEEP_VARIED_ROUND_CLOSED_PATH: &'static str =
        "unsupported: tapers, end scales and guide rails round a whole closed path";
    pub const SWEEP_TWIST_CLOSES_AT_CORNER: &'static str = "round a whole closed path the Twist Angle needs a path that runs on smoothly at the profile; the path has a corner there: move the profile to another place on the path";

    /// The geometry kernel's refusal of a sweep's Twist Angle round a whole
    /// closed path in a plane that does not turn the profile onto itself
    /// (mitcad#8102): a multiple of `step` degrees does, as the geometry
    /// writes it.
    pub fn sweep_twist_must_close(step: &str) -> String {
        format!(
            "round a whole closed path the Twist Angle must turn the profile onto itself: for this profile a multiple of {step} deg"
        )
    }

    /// The same along a path in no plane, which turns the profile by itself
    /// in one round (mitcad#8102): `angle` degrees is the nearest Twist Angle
    /// that closes.
    pub fn sweep_twist_must_close_off_plane(angle: &str, step: &str) -> String {
        format!(
            "round a whole closed path the Twist Angle must turn the profile onto itself: for this profile and path {angle} deg, or a multiple of {step} deg more or less"
        )
    }

    /// The geometry kernel's refusal of a sweep's Twist Angle of more than
    /// 1000 turns (mitcad#8200; geometry/src/path_sweep.cpp, the same text).
    /// Listed here so that the application translates it.
    pub const SWEEP_TWIST_TOO_FAR: &'static str =
        "the Twist Angle of a sweep must lie between -360000 and 360000 deg";
}

impl fmt::Display for KernelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed(message) => f.write_str(message),
            Self::Unsupported(what) => write!(f, "the geometry kernel does not support {what}"),
        }
    }
}

impl std::error::Error for KernelError {}

// Profile features (F1).

/// An unbounded plane through `origin`; `normal` is a unit vector.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane {
    pub origin: [f64; 3],
    pub normal: [f64; 3],
}

/// A directed line through `origin`; `direction` is a unit vector.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Axis {
    pub origin: [f64; 3],
    pub direction: [f64; 3],
}

/// A cylindrical face (all pieces of a split one).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Cylinder {
    /// On the cylinder's axis at the face's low end along the axis of the
    /// cylinder's surface, pointing along that axis.
    pub axis: Axis,
    pub radius: f64,
    /// The face's extent along the axis.
    pub length: f64,
    /// The material lies outside (a hole's wall).
    pub internal: bool,
}

/// What a sweep runs up to or starts from ("to object" and "from
/// object").
#[derive(Debug, Clone)]
pub enum Target<S> {
    Plane(Plane),
    /// A face of the body: its surface continued past its edges with
    /// `extend` (`isChained = false` in .f3d designs), else the face and the faces
    /// next to it.
    Face {
        body: S,
        face: FaceName,
        extend: bool,
    },
    /// A body: to its first face reached, or `through` it to the far side.
    Body {
        body: S,
        through: bool,
    },
}

/// A target moved by `offset`: a plane or a planar face along its normal
/// (turned to point along the sweep), anything else along the sweep. A
/// positive offset makes the sweep longer.
#[derive(Debug, Clone)]
pub struct Bound<S> {
    pub target: Target<S>,
    pub offset: f64,
}

/// Where a thin extrusion's wall lies relative to the profile curves: on
/// side 1 (away from the region's material: outside the outer loop, into a
/// hole), centred on them, on side 2, or on both sides by thicknesses of
/// their own (`both`, mitcad#463: [`ThinWall::thickness`] on side 1 and
/// [`ThinWall::thickness2`] on side 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WallLocation {
    Side1,
    Center,
    Side2,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThinWall {
    pub location: WallLocation,
    pub thickness: f64,
    /// The thickness on side 2 of a wall on both sides; 0 otherwise.
    pub thickness2: f64,
}

#[derive(Debug, Clone)]
pub enum SideEnd<S> {
    /// From the start, > 0. With two sides one of them may be negative
    /// (mitcad#765, signed two-sided extents): it ends on the other side's
    /// side, and the solid is the other side's from there on, its cap there
    /// named as this side's far cap and the other side tapered from the
    /// start as without it. Two distances then add up to more than zero.
    Distance(f64),
    Target(Bound<S>),
    /// Side two only, beside a side one up to a target (mitcad#6958, a
    /// symmetric extent up to an object): as far as side one along every
    /// line of the sweep, side one mirrored about the start. The extrusion
    /// is turned towards the target, whichever side of the start it lies
    /// on; both sides then have the same taper and wall.
    Mirrored,
}

/// One side of an extrusion.
#[derive(Debug, Clone)]
pub struct ExtrudeSide<S> {
    pub end: SideEnd<S>,
    /// Radians; a positive taper widens the profile away from the start
    /// (every loop moves away from the material by t tan(taper) at distance
    /// t: the outside grows, holes shrink).
    pub taper: f64,
    /// A thin extrusion's wall; both sides have one or neither.
    pub thin: Option<ThinWall>,
    /// Walls leaned one by one (Taper Edges, mitcad#3910): only the faces
    /// listed lean, each by its own angle, the others stay straight and
    /// `taper` leans none. None: every wall leans by `taper`.
    pub walls: Option<Vec<WallTaper>>,
}

/// Which way the walls of a tapered surface extrusion of curves lean
/// ([`Kernel::extrude_leaning_sheet`], mitcad#6980).
#[derive(Debug, Clone, PartialEq)]
pub struct SheetLean {
    /// Left and right are seen against this unit vector, and the curves
    /// move in the plane across it: the sketch normal, or the direction for
    /// curves that lie in no plane of a sketch.
    pub view: [f64; 3],
    /// Per chain, whether a positive taper leans its walls to its left as it
    /// runs; else to its right.
    pub left: Vec<bool>,
}

/// A wall an extrusion leans by its own angle (Taper Edges, mitcad#3910):
/// the faces named `face` (a whole face name, `F5:side(c1[c4,c2])`, its
/// pieces `#k` with it) lean by `taper` radians, measured and signed as
/// [`ExtrudeSide::taper`]: positive moves the wall away from the material
/// as it runs away from the start.
#[derive(Debug, Clone, PartialEq)]
pub struct WallTaper {
    pub face: String,
    pub taper: f64,
}

impl<S> ExtrudeSide<S> {
    /// Whether any wall of the side leans.
    pub fn leans(&self) -> bool {
        match &self.walls {
            Some(walls) => walls.iter().any(|w| w.taper != 0.0),
            None => self.taper != 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ExtrudeStart<S> {
    /// The profile plane moved along the sketch normal.
    Offset(f64),
    /// The profile projected along the sketch normal onto a plane or planar
    /// face, moved along its normal by the bound's offset; or onto a curved
    /// face (mitcad#1848), moved along the sketch normal by the offset,
    /// where the projection first reaches it from the profile's side: each
    /// side then runs its distance from that outline (every line along the
    /// direction the same length) or up to its target, without a taper.
    Object(Bound<S>),
}

/// Input of [`Kernel::extrude_feature`]: side one runs along `direction`
/// (a unit vector, the sketch normal or its reverse), side two against it.
/// Faces are named `side(<segment>)`, `outer(<segment>)` and
/// `inner(<segment>)` (thin walls), `start(<region>)` and `end(<region>)`:
/// with one side the caps at the start and the far end, with two sides the
/// far caps of side one and side two (`startFaces` and `endFaces` in .f3d designs).
/// Faces of a target where the extrusion ends are `end` (`start` for side
/// one of two).
#[derive(Debug, Clone)]
pub struct ExtrudeFeatureSpec<'a, S> {
    pub feature: FeatureUid,
    pub frame: SketchFrame,
    pub regions: &'a [ProfileRegion],
    pub direction: [f64; 3],
    pub start: ExtrudeStart<S>,
    pub side1: ExtrudeSide<S>,
    pub side2: Option<ExtrudeSide<S>>,
    /// A one-sided extrusion up to an object goes toward the object moved
    /// by its offset, as in designs saved before MitCad 0.97 (mitcad#7491);
    /// false: toward the object where it lies itself (mitcad#6978). They
    /// differ where `direction` leads away from the object and the offset
    /// is longer than the way back to it.
    pub direction_by_offset: bool,
}

/// Input of [`Kernel::revolve`]: side one turns by `angle1` radians (right
/// hand about the axis direction), side two by `angle2` the other way, or
/// side one up to `target` (a body's first face, or through it to its last
/// face, mitcad#539); at most a full turn in total. Faces are named as an
/// extrusion's; a full turn has no caps.
#[derive(Debug, Clone)]
pub struct RevolveSpec<'a, S> {
    pub feature: FeatureUid,
    pub frame: SketchFrame,
    pub regions: &'a [ProfileRegion],
    pub axis: Axis,
    pub angle1: f64,
    pub angle2: Option<f64>,
    pub target: Option<Target<S>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HoleShape {
    Simple,
    Counterbore {
        diameter: f64,
        depth: f64,
    },
    /// `angle`: the cone's full included angle.
    Countersink {
        diameter: f64,
        angle: f64,
    },
    /// A counterbore whose floor is a cone of the full `angle` narrowing to
    /// the hole (mitcad#4).
    Counterdrill {
        diameter: f64,
        depth: f64,
        angle: f64,
    },
    /// A hex pocket for a nut (mitcad#1518) about the round hole: a regular
    /// hexagon `across_flats` wide, `depth` deep from `offset` below the
    /// hole's start (0: open at the start). `angle` turns it about the axis
    /// (radians) from where its first flat's normal lies along the model's
    /// x axis projected onto the start plane (its y axis for a hole along
    /// x), as a press fit's section. `slot` (a side slot to slide the nut
    /// in) runs the pocket out sideways to `slot` from the axis, a quarter
    /// turn counterclockwise about the hole's direction from the first
    /// flat's normal: along the first flat, as wide as across the flats
    /// and as deep, its sides the first and the fourth flat carried on.
    /// Faces: `hole<i>.pocket<k>` (the flats, k from 0 counterclockwise
    /// about the hole's direction; a slot takes the second and the third
    /// away and carries the first and the fourth on), `hole<i>.pocket_floor`,
    /// `hole<i>.pocket_roof` (an offset pocket's top, a slot's too) and a
    /// slot's `hole<i>.slot_end`.
    NutPocket {
        across_flats: f64,
        depth: f64,
        angle: f64,
        offset: f64,
        slot: Option<f64>,
    },
}

#[derive(Debug, Clone)]
pub enum HoleEnd<S> {
    /// The depth to the shoulder; the drill point is beyond it.
    Distance(f64),
    /// Past every body in [`HoleSpec::bodies`], with a flat end.
    ThroughAll,
    /// Through the first material of [`HoleSpec::bodies`] along the axis,
    /// until the whole hole is out of it, with a flat end before the next
    /// (mitcad#6526).
    ToNext,
    /// The cylindrical part ends where the axis first meets the target.
    Target(Bound<S>),
    /// The hole ends on the target (mitcad#2834), a plane or a planar face:
    /// it runs past it with a flat end and is cut off by it, so that its
    /// end face lies on the target even where the target is not square to
    /// the hole. Round, straight holes only.
    OnTarget(Bound<S>),
}

/// A nut pocket's side slot to a planar exit, resolved for one position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoleSlotEnd {
    /// The nut pocket's rotation, in radians (as in `HoleShape::NutPocket`).
    pub angle: f64,
    /// Reach from the axis at the pocket's roof and floor respectively.
    pub roof: f64,
    pub floor: f64,
}

/// Input of [`Kernel::hole_tool`]: one solid of revolution per position
/// (the start point, pointing into the material), faces named
/// `<feature>:hole<i>.<part>`: `wall`, `tip` (drill point or flat bottom),
/// `cbore_wall`, `cbore_floor`, `csink`, `cdrill` (a counterdrill's cone)
/// and `top` (at the start); a nut pocket's ([`HoleShape::NutPocket`]) besides.
#[derive(Debug, Clone)]
pub struct HoleSpec<'a, S> {
    pub feature: FeatureUid,
    pub positions: &'a [Axis],
    pub diameter: f64,
    pub shape: HoleShape,
    /// A planar slot end for each position, or empty for a numeric slot or none.
    pub slot_ends: Vec<HoleSlotEnd>,
    /// The bore already exists: make just the pocket and side slot.
    pub pocket_only: bool,
    /// The drill point's full angle at the wall's end; None for a flat
    /// bottom.
    pub tip_angle: Option<f64>,
    pub end: HoleEnd<S>,
    pub bodies: Vec<S>,
    /// The wall's angle to the axis, radians: positive narrows the hole as
    /// it goes deeper (0: a cylinder).
    pub taper: f64,
    /// A press-fit hole for printed parts (mitcad#1517): its section
    /// instead of the round one, along the whole hole with a flat bottom
    /// (`diameter`, `shape`, `tip_angle` and `taper` are then not used).
    pub press_fit: Option<HolePressFit>,
    /// A print shape for holes whose axis lies parallel to the print bed
    /// (mitcad#1515): their roof instead of the round wall's upper arc;
    /// None for round holes.
    pub print_shape: Option<HolePrintShape>,
    /// Print bridging of a counterbore, or of a nut pocket at the start,
    /// that opens toward the print bed (mitcad#1516); None for none.
    pub bridging: Option<HoleBridging>,
}

/// How a recess's floor is bridged for printing (mitcad#1516).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BridgeMode {
    /// One layer closes the bore over the floor: a membrane drilled out
    /// after printing.
    Sacrificial,
    /// The first layer leaves open only a strip as wide as the hole across
    /// the recess (bridges span the recess on both sides of it), the second
    /// only the square of the hole's diameter on it (bridged across it).
    Stepped,
}

/// Print bridging of the recesses that open toward the print bed
/// (mitcad#1516): a counterbore, or a nut pocket at the hole's start with
/// no slot, whose hole goes up away from the bed leaves the bore's ring in
/// the air; its layers above the recess's floor bridge it. The stepped
/// strip runs along the direction a press fit's angle is measured from
/// (turned by a nut pocket's angle). Faces: `hole<i>.bridge0` (the first
/// layer's top; stepped, two pieces beside the square), `hole<i>.bridge0.side0`
/// and `.side1` (the strip's sides), `hole<i>.bridge0.end` (the strip's ends
/// at the recess's wall), `hole<i>.bridge1` (the square's top, four corners
/// round the bore) and `hole<i>.bridge1.side0` to `.side3` (its sides); a
/// name held by several pieces is numbered `#k`.
#[derive(Debug, Clone, PartialEq)]
pub struct HoleBridging {
    pub mode: BridgeMode,
    /// Each bridge layer's thickness, the print's layer height (above 0).
    pub layer: f64,
    /// Per position, whether its recess opens toward the bed and is
    /// bridged.
    pub holes: Vec<bool>,
}

/// The print shape of holes printed lying (mitcad#1515): over the hole's
/// cylindrical part (a counterbore's or counterdrill's wider one too) the
/// upper arc of its section gives way to two sides at 45 degrees to the
/// roof's direction, tangent to the circle, that meet at a point the
/// radius times the square root of 2 above the axis (a teardrop), or that a
/// flat roof `flat_roof` above the circle cuts short (a roof above the
/// point leaves the point). The lower arc keeps the diameter. Faces besides the round hole's: `hole<i>.roof0` and
/// `hole<i>.roof1` (the sides, counterclockwise about the hole's direction
/// after the wall), `hole<i>.roof` (the flat roof), `hole<i>.roof_end` (the
/// roof's end where the cylindrical part ends: on a flat bottom, the
/// bottom); a counterbore's `cbore_roof0`, `cbore_roof1`, `cbore_roof` and
/// `cbore_roof_end`.
#[derive(Debug, Clone, PartialEq)]
pub struct HolePrintShape {
    /// Per position, the roof's direction: a unit vector at right angles to
    /// the hole's axis, away from the print bed; None leaves that hole
    /// round.
    pub roofs: Vec<Option<[f64; 3]>>,
    /// A flat roof's height above the circle, its bridge's sag allowance
    /// (greater than zero); None for a teardrop's point.
    pub flat_roof: Option<f64>,
}

/// The section of a press-fit hole (mitcad#1517), swept from the start
/// along the hole. `angle` turns it about the axis (radians) from where the
/// first flat's normal or the first rib lies along the model's x axis
/// projected onto the start plane (its y axis for a hole along x). Faces:
/// `hole<i>.flat<k>` (a polygon's flats, counterclockwise about the hole's
/// direction), `hole<i>.wall<k>` (the bore after rib k),
/// `hole<i>.rib<k>.side0` and `.side1` (rib k's flanks before and after its
/// tip), `hole<i>.tip` (the flat bottom) and `hole<i>.top`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HolePressFit {
    /// A regular polygon of `sides` sides (6: hex, 4: square) whose flats
    /// touch a circle of the diameter `inscribed`.
    Polygon {
        sides: u32,
        inscribed: f64,
        angle: f64,
    },
    /// A round bore of the diameter `bore` with `ribs` triangular ribs
    /// evenly spaced round it, their tips on a circle of the diameter
    /// `tips`; each rib's base on the bore is twice its height wide.
    CrushRibs {
        ribs: u32,
        tips: f64,
        bore: f64,
        angle: f64,
    },
}

/// Input of [`Kernel::modeled_thread`]: the profile of `pitch` whose
/// flanks lie at `flank_angle` to the radial direction (30 degrees: the
/// 60-degree profile of ISO 68-1 and Unified; 15 degrees: the trapezoidal
/// one of ISO 2901, mitcad#893), half a pitch wide at `pitch_diameter`,
/// with flat crests and roots at the `major` and `minor` diameters, built
/// on each face: along the threaded part the material becomes the thread
/// (removed beyond the profile, added where the face lies inside the
/// crest). A thread of `starts` starts (mitcad#893) has that many grooves
/// evenly spaced round the axis, a pitch apart along it, each a helix of
/// lead `starts * pitch`; its profile in every section through the axis is
/// a single-start thread's of the same pitch.
/// `angle` (radians) turns the thread about its axis from where its
/// groove (an internal thread's tooth) spans the first half pitch from the
/// face's low end at the reference direction (the X axis projected across
/// the axis; Y for axes near X; `geometry/include/mitcad/geometry/thread.hpp`).
/// `part` limits it to (length, offset, from the high end of the
/// cylinder's axis); otherwise it covers the face and runs out through its
/// free ends. The thread's faces are named `<feature>:thread(<face>)`,
/// its pieces numbered along it, and also by their places from the nearer
/// end of the face, `<feature>:low_thread(<face>)#k` or
/// `<feature>:high_thread(<face>)#k`, their first names (mitcad#1231).
/// Extra clearance (mitcad#195, mm, 0 or more): `radial_clearance` moves
/// the whole profile along the radius away from the material (an internal
/// thread's diameters grow by twice it, an external thread's shrink), then
/// `flank_clearance` moves each flank that far perpendicular to itself
/// into the tooth, keeping the flank angle, the pitch and the crest and
/// root radii (`features::thread::check_clearance` gives the limits): each
/// flank moves `flank_clearance / cos(flank_angle)` along the axis.
/// `groove` false builds no profile, only the `chamfer` (a cosmetic
/// thread's end chamfers, mitcad#304), or the `taper`'s cone.
///
/// A taper pipe thread (`taper`, NPT and ISO 7-1, mitcad#733): `major`,
/// `minor` and `pitch_diameter` are the profile's diameters where the
/// thread starts, and every diameter changes by `taper.per_length` per
/// length along the axis away from there: smaller into an internal thread,
/// larger along an external one (1:16). The thread starts at the end of
/// its `part`; over the whole face at its free end (nothing of the body
/// beyond it: a hole's mouth, a shaft's end) where only one end is free,
/// else at the high end when `taper.high_end`, the low end otherwise. A
/// cosmetic one (`groove` false) cuts the cone of its minor diameter out of
/// an internal thread's face (the tapered bore), or the material outside
/// the cone of its major diameter off an external one, over its part; the
/// cone's faces are named `<feature>:thread_taper(<face>)`. A modelled one
/// sweeps the profile, its flanks square to the axis, along the tapered
/// helix of its pitch diameter, whose angle is measured at the start.
#[derive(Debug, Clone)]
pub struct ThreadSpec<'a> {
    pub feature: FeatureUid,
    pub faces: &'a [FaceName],
    pub pitch: f64,
    pub major: f64,
    pub minor: f64,
    pub pitch_diameter: f64,
    pub right_handed: bool,
    pub angle: f64,
    /// Per face (in the order of `faces`), the angle it is turned by
    /// instead of `angle` (a pattern's copies, mitcad#733); empty: `angle`
    /// for every face.
    pub face_angles: &'a [f64],
    pub part: Option<(f64, f64, bool)>,
    pub radial_clearance: f64,
    pub flank_clearance: f64,
    pub groove: bool,
    pub chamfer: Option<ThreadChamfer>,
    pub taper: Option<ThreadTaper>,
    /// The number of starts, 1 or more (mitcad#893): the helices' lead is
    /// `starts * pitch`.
    pub starts: u32,
    /// The flanks' angle to the radial direction, radians: half the
    /// profile's included angle (30 degrees for the 60-degree profile, 15
    /// for the trapezoidal one; mitcad#893).
    pub flank_angle: f64,
    /// The ends as threads were cut before mitcad#1300 (an import whose
    /// source program leaves them so). Without it a modelled straight
    /// thread's grooves also run out by a pitch through an end of the face
    /// beyond which material lies only on the material's side of the crest
    /// (a cone or a countersink that opens away from the thread, a shaft's
    /// end chamfer or a neck), into that face as far as they reach it; with
    /// it they run out only through free ends and stop flat at the others.
    pub flat_ends: bool,
    /// A modelled straight thread's fade (mitcad#3136, [`ThreadFadeOut`]);
    /// none without.
    pub fade: Option<ThreadFadeOut>,
    /// A thread undercut (mitcad#3137, [`UndercutSpec`]), on a modelled
    /// or a cosmetic straight thread; none without.
    pub undercut: Option<UndercutSpec>,
    /// Rounded crests and roots (mitcad#4160; the Whitworth profile's, r =
    /// 0.137329 P), mm: above 0 the radius of the arcs. Each crest is one
    /// arc tangent to both flanks touching the crest diameter, each root two
    /// arcs tangent to the flanks touching the root diameter with a flat
    /// between them where there is room; the flanks follow from the arcs
    /// (`pitch_diameter` is not used). A modelled straight thread of one
    /// start without extra clearance only; 0: flat crests and roots.
    pub rounding: f64,
    /// A modelled thread's faces whole (mitcad#4833): the pieces of each
    /// flank, root and crest, a turn each, joined into one face over all
    /// the turns (and the edges along one curve between the same two faces
    /// into one edge), each joined face holding its pieces' names, the
    /// geometry as it was; as the bodies stored in files keep threads.
    /// Without it each turn's piece is a face of its own.
    pub whole_faces: bool,
}

/// A thread undercut (mitcad#3137: ISO 4755 on an external thread, a
/// blind tapped hole's recess of IS 1369-3), a groove turned about the
/// axis at ends of each face's thread part, cut after the thread. `ends`
/// holds per face (in the order of the faces) whether its part's low and
/// its high end along the axis of the face's cylinder get one. Where the
/// part ends inside the face the groove lies past that end, `width` long
/// (the face must have that room); where the part reaches the face's end
/// it takes the last `width` of the face there (the thread must be
/// longer). From the face (or a modelled thread's crest, where that lies
/// further into the material) at the groove's thread side, a transition at
/// `angle` (radians, to the axis) to `diameter` (an external thread's
/// groove narrower than the face, a hole's recess wider), the bottom at
/// that diameter to the far end, its corner there rounded by `radius` (0:
/// none), and a wall back to the face. Its faces are named
/// `<feature>:thread_undercut(<face>)`. The kernel refuses one that does
/// not fit (`geometry/include/mitcad/geometry/thread.hpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct UndercutSpec {
    pub width: f64,
    pub diameter: f64,
    pub radius: f64,
    pub angle: f64,
    pub ends: Vec<(bool, bool)>,
    /// How a modelled thread's grooves meet the groove (mitcad#5242):
    /// without it the groove decides where they end, past the thread's end
    /// inside the face a little past where its transition reaches the
    /// thread's root (no flat wall before the groove), and always short of
    /// its corner's radius (the corner and the shoulder or the hole's floor
    /// stay whole); with it as threads were cut before: stopped flat at an
    /// end inside the face, run on through the groove where the thread
    /// reaches the face's end.
    pub flat_ends: bool,
}

/// A modelled straight thread's fade at ends of its part (mitcad#3136):
/// past such an end, inside the face, the grooves go on inside a cone that
/// runs from the root at the end to the face (or the crest, where that
/// lies further into the material) `length` further along the axis, so
/// that they taper out to the wall over that span. `ends` holds per face
/// (in the order of the faces) whether it fades past its part's low and
/// its high end along the axis of the face's cylinder. An end that fades
/// must lie inside the face with at least `length` of the face past it;
/// the kernel refuses a fade that would run past the face's end. A fade
/// takes the place of a chamfer's run-out at its end (`ThreadChamfer`'s
/// `runouts`) and is cut with `flat_ends` too.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadFadeOut {
    pub length: f64,
    pub ends: Vec<(bool, bool)>,
}

/// The taper of a taper pipe thread (see [`ThreadSpec`], mitcad#733).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThreadTaper {
    /// The diameters' change per length along the axis (1/16).
    pub per_length: f64,
    /// Over the whole face with both or neither end free: whether the
    /// thread starts at the high end of the axis of the face's cylinder.
    pub high_end: bool,
}

/// The end chamfers of a thread (mitcad#304): a cone cut at an end of each
/// face, before the profile, so that the first turn starts on the cone.
/// An external thread's cone widens from `diameter` at the end into the
/// material at `angle` (radians, to the axis), and everything outside it
/// goes; an internal thread's (a countersink) narrows from `diameter` at
/// the end, and everything inside it goes. `ends` holds per face (in the
/// order of the faces) whether its low and its high end along the axis of
/// the face's cylinder are chamfered; the kernel chamfers such an end only
/// where nothing of the body lies beyond it (a free end). The cones are
/// named `<feature>:thread_chamfer_low(<face>)` and
/// `<feature>:thread_chamfer_high(<face>)`.
///
/// `runouts` (mitcad#1300) holds per face whether a modelled straight
/// thread's part ends inside the face at its low and its high end with a
/// chamfer asked for there: the chamfer is the thread's run-out, the
/// grooves going on past the end inside a cone at `angle`, narrowing from
/// an internal thread's root (major) diameter at the end to the face,
/// widening from an external thread's root (minor) diameter to the face,
/// so that they fade out of the face. Empty: none.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadChamfer {
    pub angle: f64,
    pub diameter: f64,
    pub ends: Vec<(bool, bool)>,
    pub runouts: Vec<(bool, bool)>,
}

/// [`Kernel::extrude_feature`] with [`Kernel::extrude`]: a prism between
/// two offsets along the direction.
#[doc(hidden)]
pub fn simple_extrude<K: Kernel + ?Sized>(
    kernel: &K,
    spec: &ExtrudeFeatureSpec<'_, K::Shape>,
) -> Result<K::Shape, KernelError> {
    let unsupported = KernelError::Unsupported("this extrusion (targets, tapers or thin walls)");
    let distance = |side: &ExtrudeSide<K::Shape>| match side.end {
        SideEnd::Distance(d) if !side.leans() && side.thin.is_none() => Ok(d),
        _ => Err(unsupported.clone()),
    };
    let ExtrudeStart::Offset(offset) = spec.start else {
        return Err(unsupported);
    };
    let normal = spec.frame.normal();
    // + 0.0 turns -0.0 into 0.0.
    let base = offset * crate::profile::dot(normal, spec.direction) + 0.0;
    let one = distance(&spec.side1)?;
    let mut extrusion = ExtrudeSpec {
        feature: spec.feature,
        frame: spec.frame,
        regions: spec.regions,
        direction: spec.direction,
        start: base,
        end: base + one,
    };
    if let Some(side2) = &spec.side2 {
        // Along the reversed direction, so that the cap at the end of side
        // one is the start.
        let two = distance(side2)?;
        extrusion.direction = spec.direction.map(|v| -v);
        extrusion.start = -(base + one);
        extrusion.end = -(base - two);
    }
    kernel.extrude(&extrusion)
}

// Emboss: profiles wrapped onto cylinders (mitcad#458).

/// Input of [`Kernel::wrapped_emboss`]: the regions laid onto the cylinder
/// of `axis` and `radius` by arc length and grown radially from `radius`
/// to `to_radius` (larger: out from the axis; smaller: in towards it).
///
/// The sketch plane is parallel to the axis. A sketch point at distance `s`
/// across the axis (along `axis.direction` × the sketch side's radial
/// direction, from the line where the axis lies under the sketch) and `z`
/// along it goes to the angle `s / radius` about the axis from the radial
/// direction towards the sketch plane, at `z`: lengths along the
/// circumference are the sketch's on the cylinder of `radius`. A profile
/// must stay within one turn.
///
/// Faces are named as an extrusion's: `side(<segment>)` grown from a
/// profile segment, `start(<region>)` on the cylinder of `radius` and
/// `end(<region>)` on that of `to_radius`.
///
/// On a cone (`half_angle` not zero, mitcad#473) the sketch is the cone's
/// development, laid against it along the generator under the sketch's
/// origin: `axis` starts at the apex and points where the radius grows,
/// `radius` is the cone's radius at the sketch origin's height along the
/// axis, and `to_radius - radius` is the growth along the cone's normals
/// (outwards when positive). A sketch point at `s` across the axis and `t`
/// along it (from the origin's height) goes to the distance `hypot(s, t +
/// ρ0)` from the apex along the generator turned `atan2(s, t + ρ0) /
/// sin(half_angle)` about the axis, ρ0 = `radius / sin(half_angle)`:
/// lengths and angles on the cone are the sketch's.
#[derive(Debug, Clone, Copy)]
pub struct EmbossWrapSpec<'a> {
    pub feature: FeatureUid,
    pub frame: SketchFrame,
    pub regions: &'a [ProfileRegion],
    pub axis: Axis,
    pub radius: f64,
    pub to_radius: f64,
    /// Radians: 0 for a cylinder.
    pub half_angle: f64,
    /// The walls tilted from the normals (mitcad#1547), radians strictly
    /// between -90 and 90 degrees: positive widens the profiles away from
    /// the face (the top, or a sink's floor, larger than the foot), negative
    /// narrows them, as an extrusion's taper. The top's boundary is the
    /// foot's moved within the top surface by `|to_radius - radius|
    /// tan(taper)` along its normal there (the planar offset on the top's
    /// development, the corners where the moved edges meet); each wall is
    /// ruled between its edge on the foot and on the top. A taper that
    /// collapses a region is an error that names it. 0: walls along the
    /// normals.
    pub taper: f64,
}

// Boundary Fill (mitcad#457).

/// The cell a point picks ([`Kernel::boundary_cells`]): its solids and the
/// tools that hold it (indices into the tools, in increasing order), which
/// tell two points in one cell apart from points in two.
#[derive(Debug, Clone)]
pub struct BoundaryCell<S> {
    pub shape: S,
    pub holders: Vec<usize>,
}

/// A closed region of [`Kernel::boundary_regions`]: its solid and a point
/// inside it.
#[derive(Debug, Clone)]
pub struct BoundaryRegion<S> {
    pub shape: S,
    pub point: Vec3,
}

/// Where a point asked about lies among the regions of
/// [`Kernel::boundary_regions`].
#[derive(Debug, Clone, PartialEq)]
pub enum BoundaryPlace {
    /// Inside the closed region of this index.
    Region(usize),
    /// On a face of the tools or a plane.
    OnFace,
    /// In a region that is not closed off: points along the edges of the
    /// gap it leaks through (where the surfaces end), none when they were
    /// not found.
    Open { gap: Vec<Vec3> },
}

/// What [`Kernel::boundary_regions`] gives: every closed region, and for
/// each point asked about where it lies.
#[derive(Debug, Clone)]
pub struct BoundaryRegions<S> {
    pub regions: Vec<BoundaryRegion<S>>,
    pub places: Vec<BoundaryPlace>,
}

/// What [`Kernel::unstitch`] gives: the body left when the faces are taken
/// out (None when nothing is) and each named face as a surface body.
pub type Unstitched<S> = (Option<S>, Vec<S>);

// Gears (mitcad#472).

/// One stretch of a [`GearSweepSpec`]: `length` along the axis, while the
/// profile turns `twist` radians about the axis (right-handed about the
/// frame's normal: a right-hand helix) and moves `shift` along the frame's
/// x axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GearStep {
    pub length: f64,
    pub twist: f64,
    pub shift: f64,
}

/// Input of [`Kernel::gear_sweep`]: closed loops of named curves in the
/// frame's coordinates (the first the outer boundary, the others holes),
/// turned by `turn` about the axis (the frame's normal through its origin)
/// and moved `start` along it, swept by the steps one after another into
/// one solid. A face swept from a curve is named `<feature>:<curve's
/// name>` (pieces of several steps `#k`), the caps `<feature>:<start_name>`
/// and `<feature>:<end_name>`.
#[derive(Debug, Clone, Copy)]
pub struct GearSweepSpec<'a> {
    pub feature: FeatureUid,
    pub frame: SketchFrame,
    pub loops: &'a [Vec<crate::segments::NamedSegment>],
    pub turn: f64,
    pub start: f64,
    pub steps: &'a [GearStep],
    pub start_name: &'a str,
    pub end_name: &'a str,
}

/// Input of [`Kernel::gear_cone`]: the heel section's loops in the frame's
/// plane, ruled to their copy scaled by `scale` about the apex (on the
/// axis, `apex` along the frame's normal), and that solid's common part
/// with the blank: the closed loop `blank` in (radius, height along the
/// normal) coordinates turned about the axis. Faces are named after the
/// curves they come from, as [`Kernel::gear_sweep`] names them; the heel
/// and toe caps `<feature>:back` and `<feature>:front`.
#[derive(Debug, Clone, Copy)]
pub struct GearConeSpec<'a> {
    pub feature: FeatureUid,
    pub frame: SketchFrame,
    pub loops: &'a [Vec<crate::segments::NamedSegment>],
    pub apex: f64,
    pub scale: f64,
    pub blank: &'a [crate::segments::NamedSegment],
}

/// One section of a [`GearLoftSpec`]: a closed loop of named curves in its
/// frame's plane.
#[derive(Debug, Clone, Copy)]
pub struct GearLoftSection<'a> {
    pub frame: SketchFrame,
    pub outline: &'a [crate::segments::NamedSegment],
}

/// Input of [`Kernel::gear_loft`] (mitcad#2607): a smooth solid through
/// the sections in order, every one a loop of as many curves in the same
/// order (the first section's curves name the faces, as
/// [`Kernel::gear_sweep`] names them), the first and the last section's
/// caps `<feature>:<start_name>` and `<feature>:<end_name>`.
#[derive(Debug, Clone, Copy)]
pub struct GearLoftSpec<'a> {
    pub feature: FeatureUid,
    pub sections: &'a [GearLoftSection<'a>],
    pub start_name: &'a str,
    pub end_name: &'a str,
}

// Extrusions of a planar body face (mitcad#535).

/// Input of [`Kernel::extrude_face`]: the planar face `face` of `body`, its
/// bounded area with its holes, swept along its outward normal (against it
/// with `reversed`) by `side1` from the face moved `start` along its
/// outward normal, and with `side2` against that direction by `side2` too.
/// Distances are > 0, or one of two negative with `side1 + side2 > 0` as a
/// [`SideEnd::Distance`] of two sides may be (mitcad#765). A side may run up
/// to a target instead ([`SideEnd::Target`], mitcad#2033: a plane, a face or
/// a body, of the same body or another, moved by its offset), as a side of
/// [`Kernel::extrude_feature`] does; it takes a taper only along the face's
/// normal. One side alone of a planar face turns round towards a target
/// wholly behind its start, told without the target's offset (mitcad#6987). Faces are named after `feature` as an extrusion's:
/// `side(<edge>)` from each edge of the face, by the edge's name in the
/// body (an edge without one, a surface body's free edge, by its index
/// among the face's edges), and the caps `start(<key>)` and `end(<key>)`:
/// with one side the cap at the start and the far one, with two sides the
/// far caps of side one and of side two (the faces of a target where a side
/// ends named as its far cap); two sides built apart (a taper or a target)
/// keep what is left of the face between them as `mid(<key>)`.
#[derive(Debug, Clone)]
pub struct FaceExtrudeSpec<'a, S> {
    pub feature: FeatureUid,
    pub body: &'a S,
    /// The face's name in the body: the reference as it is found there.
    pub face: &'a FaceName,
    /// The name the caps are keyed by: the reference the feature stores.
    pub key: &'a FaceName,
    pub reversed: bool,
    pub start: f64,
    pub side1: SideEnd<S>,
    pub side2: Option<SideEnd<S>>,
    /// A direction of its own (mitcad#541), not in the face's plane: the
    /// sweep goes along it (against it with `reversed`) instead of the
    /// normal, the distances measured along it. A face that is not planar
    /// needs one, and takes no taper and no start offset.
    pub direction: Option<[f64; 3]>,
    /// Each side's taper (radians), as an extrusion's: positive widens the
    /// face away from it (its outside grows, its holes shrink); along a
    /// direction by `t tan(taper)` in the face's plane at distance `t`.
    pub taper1: f64,
    pub taper2: f64,
    /// Each side's walls leaned one by one (Taper Edges, mitcad#3910), as
    /// [`ExtrudeSide::walls`]: only the listed walls (`side(<edge>)`)
    /// lean, each by its own angle; `taper1` or `taper2` then leans none.
    pub walls1: Option<Vec<WallTaper>>,
    pub walls2: Option<Vec<WallTaper>>,
    /// The face's area offset in its plane before it is swept (mitcad#3903,
    /// mm), as a sketch profile's profile offset ([`Kernel::offset_regions`]):
    /// positive grows it (its holes shrink), negative shrinks it (its holes
    /// grow), zero leaves it as it is. The sides keep the names of the
    /// edges they come from; a target or To Next is reached by the offset
    /// area. Only a planar face; an offset that leaves nothing of it or
    /// splits it is an error.
    pub profile_offset: f64,
    /// One side alone never turns round towards its target, as in designs
    /// saved before MitCad 0.97 (mitcad#7495): with an offset longer than
    /// the way to a target behind the face it ends the rest of the offset
    /// in front of it. False: it turns (mitcad#6987).
    pub direction_by_offset: bool,
}

// Revolutions of a planar body face (mitcad#539).

/// Input of [`Kernel::revolve_face`]: the planar face `face` of `body`, its
/// bounded area with its holes, turned about `axis` by `angle1` (radians,
/// positive, the right hand way about the axis direction) and, with `angle2`,
/// that much the other way (>= 0); together at most a full turn. Faces are
/// named after `feature` as a revolution's: `side(<edge>)` from each edge
/// of the face off the axis, by the edge's name in the body (an edge
/// without one by its index among the face's edges), and the caps
/// `start(<key>)` and `end(<key>)`: with one side the face where it is and
/// the far end, with two sides the ends of side one and of side two; a
/// full turn has none.
///
/// With `target` (mitcad#5751) the face turns the positive way up to it,
/// as [`RevolveSpec::target`] does for sketch regions: `angle1` is not
/// used and there is no `angle2`; the far cap `end(<key>)` is where the
/// turn meets the target.
#[derive(Debug, Clone)]
pub struct FaceRevolveSpec<'a, S> {
    pub feature: FeatureUid,
    pub body: &'a S,
    /// The face's name in the body: the reference as it is found there.
    pub face: &'a FaceName,
    /// The name the caps are keyed by: the reference the feature stores.
    pub key: &'a FaceName,
    pub axis: Axis,
    pub angle1: f64,
    pub angle2: Option<f64>,
    /// Up to an object (mitcad#5751) instead of the angles.
    pub target: Option<Target<S>>,
}

// Dogbones (mitcad#1011).

/// Where a dogbone's relief lies at its corner ([`DogboneSpec`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DogboneKind {
    /// Along the corner's bisector: the tool moved into the corner until
    /// its circle passes through the sharp corner.
    #[default]
    Diagonal,
    /// Along a side (a T-bone): the tool kept on one face of the corner
    /// and moved along it until its circle passes through the sharp
    /// corner, notching the other face.
    AlongSide,
}

/// Input of [`Kernel::dogbone_tool`]. The edges the dogbone takes: the
/// edges `edges` names (each must be a straight inside corner); of the
/// faces `faces` names, their edges that are straight inside corners
/// parallel to `axis`, and, of a planar face across `axis` (a pocket's
/// floor, a top face), every such edge of the body with an end on the
/// face; without edges and faces, every such edge of the body. For each
/// edge a cylinder of radius `diameter / 2` runs along the whole edge,
/// its axis parallel to the edge:
///
/// - [`DogboneKind::Diagonal`]: its centre on the corner's bisector,
///   `diameter / 2 - extra` from the corner, so that its circle passes
///   `extra` beyond the sharp corner;
/// - [`DogboneKind::AlongSide`]: its centre `diameter / 2` off one face of
///   the corner (into the corner's opening) and `extra` beyond the corner
///   along that face: the face picked when the edge came from a picked face
///   of the corner, otherwise the longer of the two faces (the one that
///   reaches farther from the edge).
///
/// Faces are named after `feature`: `dogbone(<edge>)` along the cylinder,
/// `dogbone_start(<edge>)` and `dogbone_end(<edge>)` its ends, `<edge>`
/// the edge's name in the body (its index among the body's edges when it
/// has none). The cylinders are one compound, which may overlap.
#[derive(Debug, Clone, Copy)]
pub struct DogboneSpec<'a, S> {
    pub feature: FeatureUid,
    pub body: &'a S,
    pub edges: &'a [EdgeName],
    pub faces: &'a [FaceName],
    /// The router bit's axis, a unit vector.
    pub axis: [f64; 3],
    pub diameter: f64,
    pub extra: f64,
    pub kind: DogboneKind,
}

// Emboss by projection: profiles projected onto any face (mitcad#1091).

/// Input of [`Kernel::projected_emboss`]: the regions of the sketch at
/// `frame` projected along `direction` (a unit vector, not in the sketch
/// plane) onto the face `face` of `body` (every piece the name resolves
/// to), and raised from it by `depth` (mm) along the face's normals, out of
/// the material, or sunk into it when `depth` is negative: the top or floor
/// is the projected region offset by `depth`, and the walls stand along the
/// face's normals on the region's boundary, so the profile's lines follow
/// the face wherever it curves.
///
/// The line through a sketch point along the direction may meet the face
/// more than once (a sphere twice): each profile takes the piece of the
/// face nearest ahead of the sketch plane along the direction, else the
/// nearest behind it. A profile whose projection does not lie wholly on
/// that piece (part of it off the face, or past where the face turns away
/// from the direction) is refused with an error that names its region.
///
/// Faces are named after `feature` as an extrusion's: `start(<region>)` on
/// the face, `end(<region>)` the offset, `side(<segment>)` the walls.
#[derive(Debug, Clone, Copy)]
pub struct EmbossProjectSpec<'a, S> {
    pub feature: FeatureUid,
    pub frame: SketchFrame,
    pub regions: &'a [ProfileRegion],
    pub body: &'a S,
    /// The face's name in the body: the reference as it is found there.
    pub face: &'a FaceName,
    /// Further faces of the body (mitcad#4633), found as `face` is: the
    /// profiles are projected onto all the faces together, so that a
    /// profile may cross the edges between them and its piece spans
    /// several faces, grown along each one's normals into one solid. A
    /// profile is refused only when its projection falls partly or wholly
    /// off all of them. Empty: `face` alone.
    pub more_faces: &'a [FaceName],
    pub direction: [f64; 3],
    pub depth: f64,
    /// The walls tilted from the normals (mitcad#1547), radians, signed as
    /// [`EmbossWrapSpec::taper`]. Measured as the projection sees the
    /// profiles: the top is the region moved in the sketch plane by `|depth|
    /// tan(taper)`, projected and grown along the normals; the walls are
    /// ruled between foot and top. 0: walls along the normals.
    pub taper: f64,
}

// Topology counts (mitcad#1095).

/// What [`Kernel::topology_counts`] gives.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TopologyCounts {
    pub faces: usize,
    pub edges: usize,
    pub vertices: usize,
}

// Repeated parts (mitcad#1277).

/// What [`Kernel::rigid_copies`] gives for one body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RigidCopy {
    /// The body it is a copy of (an index into the bodies given): the
    /// first of its kind, itself for that one and for a body that copies
    /// none.
    pub of: usize,
    /// From body `of` onto this one, rigid; the identity for `of` itself.
    pub transform: Transform,
}

// Narrow gaps between bodies that touch (mitcad#1672).

/// What [`Kernel::face_separations`] gives for a pair of faces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceSeparation {
    /// The face of the first shape, by index in [`Kernel::faces`]' order.
    pub face_a: usize,
    /// The face of the second shape.
    pub face_b: usize,
    /// The minimum distance, mm; 0 when the faces touch or cross.
    pub distance: f64,
    /// The closest points.
    pub on_a: Vec3,
    pub on_b: Vec3,
    /// The faces' outward unit normals there (as the face is oriented in
    /// its body); zero where a face has none (an apex, a pole).
    pub normal_a: Vec3,
    pub normal_b: Vec3,
}

/// What a face is to the rays that measure walls (mitcad#8036): on a plane
/// and on a mesh body's triangles a mesh ray is exact, on any other surface
/// it is as far off as the mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallFace {
    Plane,
    Curved,
    Mesh,
}

/// A place where a mesh found a wall, for [`WallMeasure`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallProbe {
    /// The point on one side, and the face it is on by its index in
    /// [`Kernel::faces`]' order.
    pub from: Vec3,
    pub face: usize,
    /// The point on the other side, and its face.
    pub to: Vec3,
    pub exit: usize,
    /// [`WallMeasure::walls`]: how far off the mesh's wall may be, mm.
    /// [`WallMeasure::narrowest`]: how far from `from` to look.
    pub within: f64,
}

/// A wall measured on the exact faces: both points are on them, and the line
/// between them is along the normal of the first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExactWall {
    /// mm.
    pub distance: f64,
    pub from: Vec3,
    pub to: Vec3,
}

/// What [`WallMeasure::walls`] finds at a place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WallFound {
    Wall(ExactWall),
    /// No wall there: the point is beside its face's boundary, or the exact
    /// ray crosses an edge or meets no other side.
    NoWall,
    /// The ray leaves a solid nowhere: the kernel failed to find where.
    Missed,
}

/// The walls of one body on its exact faces ([`Kernel::wall_measure`]).
pub trait WallMeasure {
    /// What each face is, in [`Kernel::faces`]' order.
    fn faces(&self) -> Vec<WallFace>;

    /// Per probe the wall at the point of its face nearest to
    /// [`WallProbe::from`]: from there along the face's normal to where the
    /// ray leaves. No probe may be on a mesh's face.
    fn walls(&self, at: &[WallProbe]) -> Result<Vec<WallFound>, KernelError>;

    /// Per probe the least wall between its two faces near by, where that is
    /// less than between its points: a place where the distance between the
    /// surfaces has a minimum. None in an even wall, and where the wall is
    /// least on a boundary.
    fn narrowest(&self, at: &[WallProbe]) -> Result<Vec<Option<ExactWall>>, KernelError>;
}

// Curve tools (mitcad#1777).

/// What [`Kernel::helix_curve`] builds: a helix about the axis through
/// `origin` along `direction` (a unit vector, the way it rises), starting
/// at `origin + radius x_axis` (`x_axis` a unit vector at right angles to
/// `direction`), turning `revolutions` times right-handed about
/// `direction` (left-handed with `left_handed`) while it rises `pitch` per
/// turn and moves `growth` out from the axis per turn (negative: in).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HelixCurveSpec {
    pub origin: Vec3,
    pub direction: Vec3,
    pub x_axis: Vec3,
    pub radius: f64,
    pub pitch: f64,
    pub revolutions: f64,
    pub left_handed: bool,
    pub growth: f64,
}

/// One side's shape of [`Kernel::shape_section`]: the whole `shape` when
/// `faces` is empty, else those faces of it (each name every face it
/// resolves to).
#[derive(Debug, Clone, Copy)]
pub struct SectionPart<'a, S> {
    pub shape: &'a S,
    pub faces: &'a [FaceName],
}

// Subdivision surfaces (mitcad#1757).

/// A non-rational B-spline patch of [`Kernel::patch_body`]: degrees along u
/// and v, the poles `nu` by `nv` (pole (i, j), i along u, at `i * nv + j`),
/// the distinct knots of each direction with their multiplicities (they
/// add up to the poles plus the degree plus one), and the name of the face
/// it becomes.
#[derive(Debug, Clone, PartialEq)]
pub struct SurfacePatch {
    pub face: FaceName,
    pub u_degree: u32,
    pub v_degree: u32,
    pub nu: usize,
    pub nv: usize,
    pub poles: Vec<Vec3>,
    pub u_knots: Vec<f64>,
    pub u_mults: Vec<u32>,
    pub v_knots: Vec<f64>,
    pub v_mults: Vec<u32>,
}

/// Input of [`Kernel::patch_body`].
#[derive(Debug, Clone, Copy)]
pub struct PatchBodySpec<'a> {
    pub patches: &'a [SurfacePatch],
    /// The patches close into a solid.
    pub closed: bool,
    /// How far apart the patches' shared boundaries may lie, mm.
    pub tolerance: f64,
    /// A patch whose poles lie in one plane becomes a face of that plane
    /// (mitcad#7254: a propeller blade's flat tip); false keeps its surface.
    pub flat_as_planes: bool,
}

// Fill Cavity (mitcad#1818).

/// Input of [`Kernel::cavity_pieces`]: a box in the frame of the cap, the
/// points `origin + u x_axis + v y_axis + w normal` with `min[i] <= (u, v,
/// w)[i] <= max[i]`. `x_axis` and `normal` are unit vectors at right
/// angles, `y_axis` is `normal × x_axis`; the box's top is at `w =
/// max[2]` (the cap, 0 when `origin` lies on it), its bottom at `min[2]`.
/// Millimetres, in the body's coordinates.
#[derive(Debug, Clone, Copy)]
pub struct CavitySpec<'a, S> {
    pub feature: FeatureUid,
    pub body: &'a S,
    /// The name of the box's top face.
    pub top: &'a FaceName,
    pub origin: Vec3,
    pub x_axis: Vec3,
    pub normal: Vec3,
    pub min: Vec3,
    pub max: Vec3,
}

// Sketches on cylindrical and conical faces (mitcad#1768).

/// Input of [`Kernel::wrapped_curves`]: curves of a sketch whose plane
/// (`frame`) is parallel to the axis, laid onto the cylinder of `axis` and
/// `radius` (or the cone of `half_angle`, `axis` from its apex and `radius`
/// its radius at the frame origin's height) exactly as
/// [`EmbossWrapSpec`] lays a profile's edges, and each ruled along the
/// surface's normals from the surface moved `inner` along them to the one
/// moved `outer` (`inner < outer`, negative towards the axis). A curve that
/// closes on the face (a line once around a cylinder) makes a closed band.
#[derive(Debug, Clone, Copy)]
pub struct WrappedCurvesSpec<'a> {
    pub feature: FeatureUid,
    pub frame: SketchFrame,
    /// Each curve named by its sketch curve (`c3`).
    pub curves: &'a [crate::segments::NamedSegment],
    pub axis: Axis,
    pub radius: f64,
    /// Radians: 0 for a cylinder.
    pub half_angle: f64,
    pub inner: f64,
    pub outer: f64,
}

// Press Pull continued (mitcad#1850).

/// How [`Kernel::press_pull`] carries a face: along its own normal, the
/// new walls straight from its outline, or along its walls (turning with
/// them about their axis, or along their direction).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressPullRun {
    Straight,
    Along,
}

/// How the new piece widens or narrows over the run, outward positive:
/// each wall leaning by `angle` (radians) as an extrusion's taper leans it,
/// or the face's outline scaled about its area centre to `end` (1.1 for
/// 110 %) at the end, linearly with the run's length.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PressPullTaper {
    None,
    Draft { angle: f64 },
    Scale { end: f64 },
}

/// Input of [`Kernel::press_pull`]: `distance` (mm, not zero) is the
/// length of the path of the face's area centre, an arc's for a turn;
/// positive out of the material.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PressPullSpec {
    pub run: PressPullRun,
    pub distance: f64,
    pub taper: PressPullTaper,
}

/// How a face's walls continue ([`FaceRun`]).
#[derive(Debug, Clone, PartialEq)]
pub enum FaceAlong {
    /// The walls continue neither way: the error a person reads, with its
    /// places (the walls that stop the run) in the placed form
    /// ([`crate::notice::FeatureError::from_text`]).
    Refused { error: String },
    /// Every wall runs along `direction` (a unit vector out of the
    /// material): the face is carried along it.
    Straight { direction: [f64; 3] },
    /// Every wall is of revolution about the axis through `origin` along
    /// `axis` (a unit vector; the right hand turn about it goes out of the
    /// material): the face turns about it, its area centre `radius` from it.
    Turn {
        origin: [f64; 3],
        axis: [f64; 3],
        radius: f64,
    },
}

/// What [`Kernel::face_run`] gives: the face's area centre, its normal out
/// of the material, how far its outline reaches from the centre at its
/// farthest point (mm), and how its walls continue.
#[derive(Debug, Clone, PartialEq)]
pub struct FaceRun {
    pub centre: [f64; 3],
    pub normal: [f64; 3],
    pub reach: f64,
    pub along: FaceAlong,
}

// Isoparametric curves (mitcad#2522).

/// The surface parameter an isoparametric curve keeps ([`Kernel::iso_curves`]):
/// `u` (the curve runs along v: on a cylinder a line along its axis) or `v`
/// (it runs along u: on a cylinder a circle about its axis).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IsoParameter {
    #[default]
    U,
    V,
}

/// Where [`Kernel::iso_curves`] puts its curves.
#[derive(Debug, Clone, PartialEq)]
pub enum IsoPlace {
    /// One curve at each fraction (0 to 1) of the face's range of the held
    /// parameter, 0 at its least.
    Fractions(Vec<f64>),
    /// One curve, through the face's point nearest to this point.
    Through(Vec3),
}

/// One curve of [`Kernel::iso_curves`]: its pieces inside the face, in
/// order along it.
#[derive(Debug, Clone, PartialEq)]
pub struct IsoCurve {
    pub pieces: Vec<Curve3>,
}

/// A face sampled over its surface's parameters ([`Kernel::sheet_face_grid`],
/// mitcad#2442): column `i` at the `i`-th of `columns` equal steps of the
/// first parameter over the face's bounds, row `j` likewise of the second.
/// A face bounded by its surface's parameter lines (a loft's or a ruled
/// face) is the whole grid; a face cut out of its surface is less than it,
/// which its `area` shows.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetFaceGrid {
    pub columns: usize,
    pub rows: usize,
    /// Row by row: point `(i, j)` at `j * (columns + 1) + i`.
    pub points: Vec<[f64; 3]>,
    /// The unit normals out of the body there (the face's orientation);
    /// where the surface has none (an apex, a collapsed edge), the normal a
    /// little way inside the face.
    pub normals: Vec<[f64; 3]>,
    /// The face's own area (mm²).
    pub area: f64,
    /// The face's boundary (mitcad#2558): its outer wire and its holes,
    /// when asked for (`edge_steps` above 0), else none.
    pub wires: Vec<SheetFaceWire>,
}

/// A wire of a face's boundary in a [`SheetFaceGrid`] (mitcad#2558).
#[derive(Debug, Clone, PartialEq)]
pub struct SheetFaceWire {
    /// The face's outer wire; else a hole.
    pub outer: bool,
    /// The wire's edges in the order it runs, edges of no length (a
    /// surface's collapsed side) left out.
    pub edges: Vec<SheetFaceEdge>,
}

/// An edge of a face's boundary sampled at equal steps of its parameter,
/// in the direction its wire runs (mitcad#2558).
#[derive(Debug, Clone, PartialEq)]
pub struct SheetFaceEdge {
    /// Each point's place in the face's grid: `[x, y]`, column `i` at `x =
    /// i`, row `j` at `y = j` (fractions between them).
    pub cells: Vec<[f64; 2]>,
    /// The points on the face.
    pub points: Vec<[f64; 3]>,
    /// The unit normals out of the body there.
    pub normals: Vec<[f64; 3]>,
}

// Continuity Analysis (mitcad#2521).

/// What [`Kernel::edge_continuity`] measures with: the samples along each
/// edge (1 to 1000; the points are one more, the ends included) and the
/// tolerances of the classes: the gap (mm), the angle between the normals
/// (radians) and the curvature difference as a share of the larger
/// curvature (0.02: 2 %; of 1 / the body's size where both faces are
/// flatter).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContinuitySpec {
    pub samples: usize,
    pub gap: f64,
    pub angle: f64,
    pub curvature: f64,
}

/// What is between the faces at an edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeSides {
    /// Two faces.
    Shared,
    /// One closed face, both its sides.
    Seam,
    /// One face: a free edge.
    Open,
}

/// The class an edge reaches within the tolerances: each needs the ones
/// before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ContinuityClass {
    /// The faces do not touch within the gap tolerance.
    None,
    /// They touch.
    G0,
    /// And are tangent.
    G1,
    /// And curvature continuous.
    G2,
    /// Nothing to compare: a free edge, or no sample measured.
    Unmeasured,
}

impl ContinuityClass {
    /// The class's word in the api: `none`, `g0`, `g1`, `g2`, `unmeasured`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::G0 => "g0",
            Self::G1 => "g1",
            Self::G2 => "g2",
            Self::Unmeasured => "unmeasured",
        }
    }
}

/// One edge measured by [`Kernel::edge_continuity`]: the worst values along
/// it (the gap in mm, the angle in radians, the curvature difference in
/// 1/mm and as its share) with where they are, the samples measured (where
/// both faces have a normal), the class reached and the edge's points at
/// the samples, in order along it, in the shape's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeContinuity {
    /// The edge's name; empty when a face at it has none.
    pub name: String,
    pub sides: EdgeSides,
    pub class: ContinuityClass,
    pub samples: usize,
    pub gap: f64,
    pub angle: f64,
    pub curvature: f64,
    pub curvature_share: f64,
    pub gap_at: [f64; 3],
    pub angle_at: [f64; 3],
    pub curvature_at: [f64; 3],
    pub points: Vec<[f64; 3]>,
}

/// What [`Kernel::check_geometry`] checks with (mitcad#3113): free edges at
/// most `gap` mm apart are a candidate gap, edges shorter and faces
/// narrower than `small` mm are small, and with `intersections` faces are
/// checked for crossing each other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeometryCheckSpec {
    pub gap: f64,
    pub small: f64,
    pub intersections: bool,
}

/// What [`Kernel::check_geometry`] found in a body (mitcad#3113).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GeometryCheckReport {
    /// The body has a solid; else it is a surface body.
    pub solid: bool,
    /// The kernel's checker finds the body valid.
    pub valid: bool,
    /// The check for crossing faces could not finish.
    pub intersections_failed: bool,
    pub faces: usize,
    pub edges: usize,
    pub vertices: usize,
    /// Every finding found per kind (its word), also those not listed, in
    /// the check's order of the kinds.
    pub counts: Vec<(String, usize)>,
    /// The findings listed (at most 200 of a kind): by kind, the openings
    /// in the order of the body's open boundaries.
    pub findings: Vec<GeometryFinding>,
    /// The body's openings as a definition names them, in the order of its
    /// open boundaries ([`GeometryFinding::opening`], [`FreeEdgeName`]).
    pub openings: Vec<OpeningName>,
}

/// An opening as a definition names it (Patch's `opening`, mitcad#1927):
/// the primary names of the faces its edges bound, sorted, and its place
/// among the openings along the same faces.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OpeningName {
    pub faces: Vec<String>,
    pub index: usize,
}

/// A free edge, which has no name of its own, as the view names a single
/// free edge (mitcad#1955): the opening it lies on (an index of
/// [`GeometryCheckReport::openings`]) and its middle.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FreeEdgeName {
    pub opening: usize,
    pub at: [f64; 3],
}

/// One finding of [`Kernel::check_geometry`] (mitcad#3113), in the shape's
/// coordinates.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GeometryFinding {
    /// `opening`, `gap`, `non_manifold_edge`, `non_manifold_vertex`,
    /// `collapsed_edge`, `small_edge`, `collapsed_face`, `small_face`,
    /// `self_intersecting_face`, `intersecting_faces`, `orientation`,
    /// `inside_out` or `invalid`.
    pub kind: String,
    /// `invalid`, `opening` (expected of a surface body) or `warning` (by a
    /// limit).
    pub severity: String,
    /// Invalid geometry's part: `vertex`, `edge`, `face` or `shell`; empty
    /// for the other kinds.
    pub part: String,
    /// What it is about, by name: what is shown and framed. Free edges are
    /// not among the edges: an opening names its loop (`opening`), the
    /// other findings their free edges (`free_edges`).
    pub faces: Vec<String>,
    pub edges: Vec<String>,
    pub vertices: Vec<String>,
    /// An opening's loop: an index of [`GeometryCheckReport::openings`].
    pub opening: Option<usize>,
    /// Its free edges, by their openings.
    pub free_edges: Vec<FreeEdgeName>,
    /// The faces, edges and vertices it is about that have no name and
    /// are not named by their opening.
    pub unnamed: usize,
    /// Its measure, mm: an opening's length, a gap's smallest distance, an
    /// edge's length, a face's width (twice its area over its perimeter).
    pub value: f64,
    /// A gap's largest distance along the shorter of its edges, mm.
    pub largest: f64,
    /// An opening whose edges close up.
    pub closed: bool,
    /// A point of it.
    pub at: [f64; 3],
    /// A gap's closest points.
    pub from: [f64; 3],
    pub to: [f64; 3],
    /// The bounds of what it is about.
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// The kernel's status names (invalid geometry, intersecting faces);
    /// `the surface folds over itself` for a face whose surface folds
    /// inside its boundary (mitcad#3307).
    pub detail: String,
}

/// One edge of a gap between bodies (mitcad#3307): its body (an index of
/// the bodies given to [`Kernel::check_gaps_between`]) and the edge by
/// name (`edges`), or by its opening in that body (`free_edges`, an index
/// of [`BodyGapsReport::openings`] of the body, its middle in the body's
/// coordinates), or counted in `unnamed`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GapSide {
    pub body: usize,
    pub edges: Vec<String>,
    pub free_edges: Vec<FreeEdgeName>,
    pub unnamed: usize,
}

/// A gap between free edges of two bodies (mitcad#3307), the lower body
/// index first.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BodyGap {
    pub sides: [GapSide; 2],
    /// The smallest distance and the largest along the shorter edge, mm.
    pub value: f64,
    pub largest: f64,
    /// The closest points where the bodies are placed, `from` on the first
    /// side's edge; the same points in the first body's coordinates.
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub from_in_first: [f64; 3],
    pub to_in_first: [f64; 3],
    /// The bounds of the two edges where the bodies are placed.
    pub min: [f64; 3],
    pub max: [f64; 3],
}

/// What [`Kernel::check_gaps_between`] found (mitcad#3307).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BodyGapsReport {
    /// Every gap found, also those not listed.
    pub found: usize,
    /// The gaps listed (at most 200), by their bodies, then their edges.
    pub gaps: Vec<BodyGap>,
    /// Each body's openings as a definition names them, in the order of
    /// the bodies.
    pub openings: Vec<Vec<OpeningName>>,
}

/// A corner of a vertex chamfer ([`Kernel::vertex_chamfer`], mitcad#3943):
/// the vertex and its distances along its edges, millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VertexChamfer<'a> {
    pub vertex: &'a VertexName,
    pub distances: VertexChamferDistances<'a>,
}

/// How far a vertex chamfer's corner reaches along its three edges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VertexChamferDistances<'a> {
    /// One distance along each of the vertex's three edges.
    Equal(f64),
    /// Each of the vertex's three edges with its own distance.
    Edges(&'a [(EdgeName, f64)]),
}

// Sketches on general cones and cylinders (mitcad#4290).
/// How a face is made of straight lines ([`Kernel::face_rulings`],
/// mitcad#4290).
#[derive(Debug, Clone, PartialEq)]
pub enum FaceRulingKind {
    /// It lies in a plane.
    Plane,
    /// Its straight lines meet in one point, `apex`: a general cone (it
    /// unrolls flat about the apex).
    Cone { apex: Vec3 },
    /// Its straight lines all run along `direction` (a unit vector): a
    /// general cylinder (it unrolls flat across them).
    Cylinder { direction: Vec3 },
    /// Its tangent plane stays the same along each straight line (it
    /// unrolls flat), but the lines neither meet in one point nor run
    /// side by side.
    Tangent,
    /// It is made of straight lines along which it turns: it does not
    /// unroll flat.
    Twisted,
    /// It bends two ways (a sphere, a torus, most free-form faces): it does
    /// not unroll flat.
    Bent,
}

/// A face's straight lines ([`Kernel::face_rulings`], mitcad#4290).
#[derive(Debug, Clone, PartialEq)]
pub struct FaceRulings {
    pub kind: FaceRulingKind,
    /// For a general cone or cylinder: a curve on the face (or on its
    /// surface where the face is trimmed) that crosses each of its straight
    /// lines once over the face's whole range, through `point`; else the
    /// point itself.
    pub across: Curve3,
    /// The face's point at the middle of its parameters.
    pub point: Vec3,
    /// The face's unit normal there, out of the material (a surface body's
    /// as its face is oriented).
    pub normal: Vec3,
}

/// Regions drawn on a face raised or sunk along its normals
/// ([`Kernel::face_emboss`], mitcad#4290).
#[derive(Debug, Clone, Copy)]
pub struct FaceEmbossSpec<'a, S> {
    pub feature: FeatureUid,
    pub body: &'a S,
    pub face: &'a FaceName,
    pub regions: &'a [FaceRegion],
    /// Millimetres along the face's normals: out of the material when
    /// positive, into it when negative; not 0.
    pub offset: f64,
}

/// A region on a face ([`FaceEmbossSpec`]): its loops, the outer one first,
/// each its curves on the face end to end round it, named after their
/// profile segments; `key` names the region's caps.
#[derive(Debug, Clone, PartialEq)]
pub struct FaceRegion {
    pub key: String,
    pub loops: Vec<Vec<crate::sweeps::PathCurve>>,
    /// A tapered region's top (mitcad#4312): for each loop, curves on the
    /// face as many as the loop's, end to end in the same order, whose
    /// images moved `offset` along the face's normals bound the top (each
    /// wall ruled between a loop's curve and its top's). Empty: the top is
    /// bounded by the loops' own images, the walls along the normals.
    pub tops: Vec<Vec<crate::sweeps::PathCurve>>,
}

/// A band between two curves ([`Kernel::ruled_bands`], mitcad#4290): the
/// points of `from` and `to` at the same parameter joined by straight
/// lines; both curves run over the same parameter range.
#[derive(Debug, Clone, PartialEq)]
pub struct RuledBand {
    pub name: String,
    pub from: Curve3,
    pub to: Curve3,
}

// Knurls (mitcad#4614).
/// The form of a knurl (DIN 82, ISO 13444).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnurlForm {
    /// Grooves along the axis (RAA).
    Straight,
    /// Grooves winding as a left-hand thread's (RBL).
    DiagonalLeft,
    /// Grooves winding as a right-hand thread's (RBR).
    DiagonalRight,
    /// Both diagonal sets crossing, raised points (RGE).
    CrossedRaised,
    /// Both diagonal sets crossing, sunken points (RGV).
    CrossedSunken,
}

/// One face of a [`KnurlSpec`]: the grooves of each set round it and their
/// depth below the face (mm).
#[derive(Debug, Clone, PartialEq)]
pub struct KnurlFace {
    pub face: FaceName,
    pub teeth: u32,
    pub depth: f64,
}

/// Input of [`Kernel::knurl`]. Developed onto the face, each groove is a
/// 90-degree V with a sharp root, `depth` deep; the teeth between keep a
/// flat on the face's own cylinder. The grooves of the diagonal and
/// crossed forms lie at `angle` (radians) to the axis. `part`: the whole
/// face without, else (length, offset, measured from the end the
/// cylinder's axis points to) as a thread's.
#[derive(Debug, Clone, Copy)]
pub struct KnurlSpec<'a> {
    pub feature: FeatureUid,
    pub form: KnurlForm,
    pub angle: f64,
    pub faces: &'a [KnurlFace],
    pub part: Option<(f64, f64, bool)>,
}

/// What [`Kernel::knurl`] gives: the knurled body and the knurled bands
/// alone.
#[derive(Debug, Clone)]
pub struct Knurled<S> {
    pub body: S,
    pub band: S,
}

// Faces narrower than a tolerance (mitcad#4822).
/// What [`Kernel::clean_sliver_faces`] gives: the new body, how many faces
/// it took out, and a line per face it took out or kept near the limit
/// (width and length in mm), for the import's trace.
#[derive(Debug, Clone)]
pub struct SliverCleaned<S> {
    pub body: S,
    pub faces: usize,
    pub details: String,
}

// Wrap Body (mitcad#5024).
/// Input of [`Kernel::wrap_body`], in model millimetres: `origin` the foot
/// of the axis on the neutral plane, `along` the axis' direction, `away`
/// the neutral plane's normal pointing away from the axis (unit vectors at
/// right angles), `radius` the axis' distance from the plane (above 0).
/// `full_turn` (mitcad#5420): the body goes once round the axis, its
/// width across it 2π `radius` (within 1e-9 of it as the model measures
/// it); the kernel takes the radius from its own measure of the width, so
/// that the body's two ends meet exactly, and joins a solid's meeting
/// ends into one closed ring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WrapBodySpec {
    pub origin: Vec3,
    pub along: Vec3,
    pub away: Vec3,
    pub radius: f64,
    pub full_turn: bool,
}

impl WrapBodySpec {
    /// The map from model coordinates into the wrap's: x across the axis
    /// (s), y along it (t), z away from it (h).
    pub fn to_local(&self) -> Transform {
        let across = mitcad_vec3::cross(self.along, self.away);
        let rows = [across, self.along, self.away];
        Transform {
            linear: rows,
            translation: rows.map(|row| -mitcad_vec3::dot(row, self.origin)),
        }
    }
}

// Face sets (mitcad#5629).
/// One edge of a body as the boundary of a set of faces reads it
/// ([`Kernel::face_set_edges`]).
#[derive(Debug, Clone, PartialEq)]
pub struct FaceSetEdge {
    /// The faces it lies between, by their index among the body's faces;
    /// None where it has none (a free edge); the same face twice for a
    /// seam.
    pub faces: [Option<usize>; 2],
    /// Its end vertices, by their index among the body's vertices; the
    /// same one twice for a closed edge; None where it has none.
    pub vertices: [Option<usize>; 2],
    /// Its length (mm); 0 for a degenerate edge.
    pub length: f64,
    /// It lies on the outer wire of a face of the set (not on a hole of
    /// that face).
    pub outer_wire: bool,
}

/// What [`Kernel::face_set_edges`] gives: the set's faces by their index
/// among the body's faces, each once, and the edges on them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FaceSetEdges {
    pub faces: Vec<usize>,
    pub edges: Vec<FaceSetEdge>,
}

// Surface types of faces (mitcad#5960).
/// A face's surface type ([`Kernel::face_surface_types`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceSurfaceType {
    /// Its stored surface's type: `plane`, `cylinder`, `cone`, `sphere`,
    /// `torus`, `spline` (a B-spline or Bezier surface), `revolution`,
    /// `extrusion`, `offset`, `other`, or `mesh` for a face without a
    /// surface (a mesh body's).
    pub surface: String,
    /// For a `spline` face within 1e-7 mm of a plane, cylinder, cone,
    /// sphere or torus all over: that surface's type (`plane` to `torus`);
    /// None otherwise.
    pub analytic: Option<String>,
}

// Flatten (mitcad#6260).
/// Input of [`Kernel::flatten_faces`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlattenSpec<'a> {
    /// The faces, the first one the one that stays where it is; none: every
    /// face of the body.
    pub faces: &'a [FaceName],
    /// Edges where the net is cut open; one between no two of the faces
    /// changes nothing.
    pub cut_edges: &'a [EdgeName],
    /// A point on a face that closes round its axis: the face opens along
    /// its straight line through it.
    pub seam: Option<Vec3>,
    /// The net in the XY plane, its outward side up, the lower left corner
    /// of its box at the origin; otherwise in the plane of the first face
    /// (its own, or the one that touches it where its development starts).
    pub on_xy: bool,
}

/// A fold of a flattened net: a straight edge between two of its faces and
/// the angle the source's faces are turned by there (radians), above 0
/// where they rise towards the side the net is seen from, its faces'
/// outward side. Faces that go on smoothly into each other have none.
#[derive(Debug, Clone, PartialEq)]
pub struct FlattenFold {
    pub edge: EdgeName,
    pub angle: f64,
}

/// What [`Kernel::flatten_faces`] gives.
#[derive(Debug, Clone, PartialEq)]
pub struct Flattened<S> {
    pub shape: S,
    pub folds: Vec<FlattenFold>,
}

// Rebuild Surface (mitcad#6976).
/// Input of [`Kernel::rebuild_surface`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RebuildSpec {
    /// The farthest a rebuilt face may lie from the face it was (mm, more
    /// than 0).
    pub tolerance: f64,
    /// The degree and the spans; None: the fewest control points found
    /// within the tolerance.
    pub chosen: Option<RebuildSpans>,
    /// What a face keeps at its edges: the edges (G0), also its tangent
    /// plane (G1), also its curvature across them (G2).
    pub continuity: crate::surfaces::PatchContinuity,
}

/// A chosen basis of a rebuilt face: the degree both ways and the spans
/// along U and V.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RebuildSpans {
    pub degree: u32,
    pub u: u32,
    pub v: u32,
}

/// What became of a face [`Kernel::rebuild_surface`] was asked to rebuild.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RebuildOutcome {
    Rebuilt,
    /// Not a B-spline: it has no control points and stays.
    OtherSurface,
    /// It has the fewest control points a face can have and stays.
    Fewest,
    /// No fewer control points stay within the tolerance and keep its
    /// edges: it stays.
    NoneWithin,
}

/// A face of [`RebuiltSurface`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FaceRebuild {
    /// Its name.
    pub face: String,
    pub outcome: RebuildOutcome,
    /// Its control points along U and V, before and after (the same for a
    /// face that stayed, 0 for another surface type).
    pub before: [u32; 2],
    pub after: [u32; 2],
    /// The largest distance between the face as it was and as rebuilt (mm)
    /// and where it is.
    pub deviation: f64,
    pub at: [f64; 3],
}

/// What [`Kernel::rebuild_surface`] gives.
#[derive(Debug, Clone, PartialEq)]
pub struct RebuiltSurface<S> {
    pub shape: S,
    /// The faces asked for, in the body's order.
    pub faces: Vec<FaceRebuild>,
}
