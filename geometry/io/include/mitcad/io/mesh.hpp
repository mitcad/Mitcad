// SPDX-License-Identifier: MIT
#pragma once

// Triangulation of B-rep bodies for mesh export and mesh bodies for display.

#include <array>
#include <cstddef>
#include <cstdint>
#include <string>
#include <utility>
#include <vector>

#include <GeomAbs_SurfaceType.hxx>
#include <IMeshTools_MeshAlgoFactory.hxx>
#include <Message_ProgressRange.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangulation.hxx>
#include <Standard_Handle.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/io/body.hpp"

namespace mitcad::io {

// Mesh refinement presets for export.
enum class Refinement {
  Low,    // 0.1 mm deviation, 30 degrees between normals, 5 000 triangles a face
  Medium, // 0.03 mm, 15 degrees, 20 000 triangles
  High,   // 0.01 mm, 8 degrees, 50 000 triangles
};

// How long a stopped meshing waits for the faces being triangulated to end
// (mitcad#846), unless its options say otherwise
// (MeshOptions::abandon_seconds): a face still not done by then is abandoned
// (mesh_in_place).
constexpr double kMeshAbandonSeconds = 2.0;

// Tolerances of a triangulation.
struct MeshOptions {
  // Largest distance between the mesh and the surface (surface deviation),
  // in mm; with `relative`, a fraction of each edge's size instead.
  double linear_deflection = 0.03;
  // Largest angle between the normals of neighbouring facets, in radians.
  double angular_deflection = 0.2617993877991494; // 15 degrees
  bool relative = false;
  // About how many triangles a doubly curved face may get at most (0: no
  // limit, `linear_deflection` everywhere). A face whose deviation would
  // give it more meshes with a larger deviation instead, which grows with
  // the face's size (face_deviation_floor), so that a sphere of metres
  // gets about as many triangles as one of centimetres (mitcad#398). The
  // edges keep `linear_deflection`, so neighbouring faces still share
  // their nodes. Small faces are meshed as without a limit. Cylinders and
  // cones (whose triangles are mostly their edges' points) mesh at most as
  // finely as a turn in face_triangles / 40 straight pieces, 500 for the
  // view's 20 000 (mitcad#438): their faces and the edges that bound them
  // mesh with that turn's deviation, 2e-5 of the radius for 500, where it
  // is more than `linear_deflection` (radii over half a metre at 0.01 mm;
  // BRepMesh cuts an edge at half its deviation, so a circle gets about
  // 700 points), an edge at the smallest floor of the faces it bounds
  // (planes having no say) and its own curve's. Smaller cylinders and
  // cones are meshed as without a limit.
  std::size_t face_triangles = 0;
  // Planes triangulated through OCCT's Delabella base triangulation (a
  // sweep-hull Delaunay of the boundary's points) and then the same
  // constrained Delaunay as by default, instead of the default incremental
  // (Watson) insertion of the points: the same nodes, edges and deviation,
  // other triangles. The default's insertion grows much faster than
  // linearly with the points: a plane with 83 small holes (12 000 points
  // at the view's deviation) takes about 0.5 s, Delabella's 30 ms
  // (mitcad#635). The view's interactive preview tier (ViewTessellation.hpp).
  // Tori go through Delabella's base triangulation whatever this says
  // (mitcad#1624): the default's insertion left out many of a thin
  // rounding's inside nodes and spanned triangles over the whole rounding.
  bool fast_planes = false;
  // With fast_planes: each plane's triangulation checked (mitcad#644). A
  // plane that Delabella leaves without one, or whose triangles' area
  // differs from the area its boundary's discretization encloses (the
  // outer wire's polygon less the holes', in the plane's parameters) by
  // more than 0.1 % of it or 0.001 mm², whichever is larger, is
  // triangulated again by the default insertion. Delabella's base
  // triangulation can cover a sliver many times over, or leave a regular
  // face undrawn where the default meshes it; the default's result is
  // kept as it comes, a face it fails on left undrawn. The check is one
  // area sum per plane. The view's final tier (ViewTessellation.hpp).
  bool check_planes = false;
  // The view's deviation by size (mitcad#1275): above 0, a shape meshes
  // with this fraction of its bounding box's diagonal where that is more
  // than `linear_deflection` (shape_deviation), its edges and its faces'
  // insides alike, so that a small precise part keeps the fine deviation
  // and a large one is not meshed finer than a pixel of it at a zoom that
  // shows it whole. The shape is each of mesh_all_in_place's shapes, the
  // shape of mesh_in_place and triangulate, and the shape a presentation
  // draws (use_bounded_presentation_meshes). Faces whose deviation the
  // size alone raised record `linear_deflection` as their triangulation's
  // deviation: the edges' polygons keep the deviation they were cut at,
  // so a meshing that asks for a finer one meshes their faces again all
  // the same (their edges are outdated), and the view's drawers, which ask
  // for `linear_deflection`, find them meshed finely enough. 0: none.
  double size_deviation = 0.0;
  // The most the size gives (0: no most).
  double size_deviation_max = 0.0;
  // The largest angle between the normals of neighbouring facets inside a
  // face, in radians (BRepMesh's interior angle); 0 for BRepMesh's own,
  // twice angular_deflection. Edges keep angular_deflection, which BRepMesh
  // cuts them at half of.
  double interior_angle = 0.0;
  // With face_triangles: a face whose triangulation came out with more
  // triangles than face_triangles, or a small one with more than a quarter
  // of a triangle per square of its deviation in its area (at least 200;
  // a B-spline face of 5 mm² got 17 000 from its knots, its deviation or
  // not), is triangulated again with a larger
  // deviation and angle inside it, in proportion to the excess, until it
  // is within (at most three times; the edges stay as they are, so a face
  // whose boundary alone has more points keeps what it gets). With
  // small_circle_segments too, a face that is not a plane and whose
  // boundary alone has more points than half of face_triangles has its
  // curved edges (other than lines and circles) cut by their size as small
  // circles are, and its inside alike: the deviation holds, the angle
  // gives way (mitcad#4726: a screw's thread faces of 150 turns, 18 000
  // boundary points each at the view's angle, were given up unshaded after
  // the view's time for a face). The floors
  // above are an estimate from the surface's curvature and leave small
  // faces alone; a small part's B-spline faces got 56 000 triangles each at
  // the view's 0.01 mm (mitcad#1275). Planes, whose triangles are their
  // boundary's, are left as they are. Such a face records the deviation it
  // was asked for, so that the same options keep it.
  bool hold_face_triangles = false;
  // Whether indexed_mesh measures each face's triangles against its surface
  // and splits those the mesher left more than twice linear_deflection off
  // (hold_deviation, mesh_hold.hpp): for a toolpath, which cuts what the
  // mesh says. Every meshing splits a free-form face whose surface its
  // triangles leave (mitcad#8095, surface_left); this measures every kind of
  // face, and by the parameters alone.
  bool measured = false;
  // Small circles by their size (mitcad#879), the view's "Adaptive" small
  // circles: above 0, a circle or an arc of one that the deviation alone
  // cuts into fewer pieces a turn than `angular_deflection` does is cut by
  // the deviation alone, but into at least this many pieces a turn (an arc
  // into its share of them); a larger circle keeps the angle
  // (small_circle_angle). Done with BRepMesh's own means: such an edge gets
  // the wider angle as its own angular deflection and is discretized again
  // after BRepMesh's edges, and a cone, torus or sphere face of such a
  // radius (its largest) is triangulated with the angles widened as far
  // (its deviation not halved, as BRepMesh's faces take it), so that its
  // inside agrees with its edges. Cylinders and planes have no points of
  // their own inside: their triangles follow their edges. A design of
  // thousands of small holes took 40 million triangles at the view's 12
  // degrees (60 pieces a turn for every hole). 0: the angle for every
  // circle, as before (the exports' presets, the view's "Full detail").
  int small_circle_segments = 0;
  // A body swept along a route with a section small beside its length (a
  // Flex item, mitcad#1713; geometry::Shape::display_section): above 0, the
  // section's size (mm). Its faces' insides mesh with a deviation of
  // kSectionDeviation of it where that is more than the shape's, and
  // BRepMesh's parameters (a B-spline's knots) at least kSectionStep of it
  // apart (its MinSize): the size of the whole route made a hose of 1 mm
  // over 124 mm mesh to 78 000 triangles at 0.11 mm, 1.4 s, held then to
  // 3 500, and a flat cable's faces to 200 000 each, 34 s. The edges keep
  // the shape's deviation. 0: none.
  double section = 0.0;
  // The longest one face's triangulation may take (seconds, mitcad#3031),
  // with a range that can be stopped (mesh_in_place): a face whose
  // triangulation has not ended by then is given up as one OCCT's mesher
  // fails on, left without a triangulation (MeshReport::overdue). The
  // other faces go on on other threads, and once they are done the
  // meshing ends without waiting for it; the face's thread goes on in the
  // background as an abandoned one (abandoned_faces) and its result is
  // discarded. The view's tiers (app/view/ViewTessellation.hpp): a
  // preview whose result had a face the mesher did not finish waited 78 s
  // for a Cancel. 0: no limit (the exports, and every meshing without such
  // a range).
  double face_seconds = 0.0;
  // How long a stopped meshing waits for the faces under way before it
  // abandons them (seconds, mitcad#7292), with a range that can be stopped.
  // A job whose Cancel is to end within a second waits less than the view.
  double abandon_seconds = kMeshAbandonSeconds;

  // For the view alone (mitcad#8122): a face that is not a plane and that
  // OCCT's mesher does not triangulate at the deviation and angles asked for,
  // by either base algorithm, is triangulated more coarsely (at most three
  // times, each at twice the deviation before and wider angles, up to 30
  // degrees) instead of left as a hole. The points on its edges stay as they
  // are. MeshReport::faces_coarser counts such faces, and their
  // triangulations record the deviation they were made at. An export or a
  // measurement never sets it: it gives an error or a warning that says
  // which face could not be meshed (untriangulated_face).
  bool coarser_on_failure = false;

  MeshOptions() = default;
  // The first six, as an aggregate of them before mitcad#1275; the others
  // as by default.
  MeshOptions(double linear, double angular, bool relative_to_edges, std::size_t triangles, bool fast,
              bool checked)
      : linear_deflection(linear), angular_deflection(angular), relative(relative_to_edges),
        face_triangles(triangles), fast_planes(fast), check_planes(checked) {}

  static MeshOptions from(Refinement refinement);
};

// The deviation (mm) a shape meshes with (MeshOptions::size_deviation,
// mitcad#1275): `linear_deflection`, or size_deviation times the diagonal
// of the shape's bounding box (from its geometry, as the shape is without
// its own location, so that a body and its copies moved elsewhere agree)
// where that is more, at most size_deviation_max. Between the two it is
// taken in steps of the square root of 2 from linear_deflection, the step
// at or below the size's, so that a body that changes a little keeps its
// deviation (and the faces a change left as they were their meshes).
double shape_deviation(const TopoDS_Shape& shape, const MeshOptions& options);

// The angular deflection (radians) an edge on a circle of `radius` is
// discretized with under MeshOptions::small_circle_segments (mitcad#879),
// given the edge's deviation and angular deflection as BRepMesh set them.
// BRepMesh cuts an edge in steps of the smaller of the step whose sag is
// half its deviation, 2 acos(1 - deviation / (2 radius)), and half its
// angle. Where the deviation's step is the smaller, `angle` as it is (a
// large circle: the same mesh in both choices); else twice the deviation's
// step, at most twice the step of `segments` pieces a turn (a hair over
// it, so that a full circle comes out in exactly that many), so that the
// edge is cut by the deviation alone, in at least `segments` pieces a
// turn. `angle` as it is when `segments` is 0 or less, or the radius or
// the deviation is not above 0 or not finite. For a face (a cone's, a
// torus's or a sphere's, whose deviation BRepMesh does not halve), pass
// twice its deviation and twice its angle, and take half the result.
double small_circle_angle(double radius, double deviation, double angle, int segments);

// The area (mm²) a plane's triangulation covers, and the area its edges'
// polygons on it enclose (the outer wire's less the holes'), both in the
// plane's parameters, which are lengths; -1 for both when the face is not
// a plane, has no triangulation with parameter nodes, or an edge has no
// polygon on it. What MeshOptions::check_planes compares, measured on a
// meshed face (tests, mitcad#644).
struct PlaneMeshArea {
  double triangles = -1.0;
  double boundary = -1.0;
};
PlaneMeshArea plane_mesh_area(const TopoDS_Face& face);

// Whether a plane's triangulated area fits the area its boundary encloses
// (MeshOptions::check_planes): within 0.1 % of it or 0.001 mm², whichever
// is larger.
bool plane_area_fits(double triangulated, double boundary);

// For tests (mitcad#644): the algorithms MeshOptions::fast_planes takes a
// plane's triangulation from, in place of Delabella's, for the meshings
// started after the call (a stand-in that fails or covers too much, which
// check_planes must catch); a null handle restores Delabella's.
void use_fast_plane_algorithms_for_tests(const occ::handle<IMeshTools_MeshAlgoFactory>& factory);

// For tests (mitcad#846): the algorithms every face's triangulation is
// taken from in place of the default insertion (also check_planes' second
// triangulation, and a failed face's by the other base algorithm), for the
// meshings started after the call (a stand-in for
// a face that does not end); a null handle restores the default.
void use_face_algorithms_for_tests(const occ::handle<IMeshTools_MeshAlgoFactory>& factory);

// The workers of abandoned meshings (mesh_in_place, mitcad#846) that have
// not ended yet, in the whole process: each was triangulating a face, or
// about to take the next, when its meshing was abandoned, and goes on
// inside OCCT's mesher until the face ends (it may never), then releases
// the meshing's data. While this is not 0, a process must end without its
// static destructors (std::_Exit), which would tear down OCCT's and the C++
// runtime's state under them and crash the process at its end (mitcad#936,
// as for the imports' abandoned threads, mitcad#82): the application,
// mitcad-cli and mitcad-geomtool do.
std::size_t abandoned_faces();

// The smallest surface deviation (mm) that keeps a face's mesh within
// about `face_triangles` triangles: proportional to the integral of the
// square root of the surface's Gaussian curvature over the face (a
// sphere's or torus's, zero for planes and extrusions, whose triangle
// count does not grow with their size), estimated over the face's
// parameter range. 0 without a limit or for a face too small to need one
// (its box's diagonal below the deviation times face_triangles divided by
// 3.2). For a cylinder or a cone, the deviation of a turn round it (at the
// cone's largest radius on the face) in face_triangles / 40 straight
// pieces, when that is more than `deviation`, else 0 (mitcad#438).
double face_deviation_floor(const TopoDS_Face& face, double deviation, std::size_t face_triangles);

// A triangulated copy of the shape; the shape itself is not modified (OCCT
// keeps triangulations in the faces, so meshing the original would change
// what other users of the shape see). A mesh body, or any shape with a face
// that has no surface, is returned as it is. Stopped by `range` as
// mesh_in_place is, it throws Cancelled (mitcad#6426).
TopoDS_Shape triangulate(const TopoDS_Shape& shape, const MeshOptions& options,
                         const Message_ProgressRange& range = Message_ProgressRange());

// What one meshing did (mitcad#635): its faces, those whose triangulation
// met the options and was kept, those meshed and those OCCT's mesher failed
// on, how long each of BRepMesh's phases took (milliseconds: building its
// model of the faces, discretizing the edges, healing the model and
// raising faces to their floors, checking the triangulations there are,
// triangulating the faces, writing the triangulations into the faces) and
// the faces that took longest, slowest first.
struct MeshReport {
  std::size_t faces = 0;
  std::size_t kept = 0;
  std::size_t meshed = 0;
  std::size_t failed = 0;
  // Planes triangulated again by the default insertion after Delabella's
  // triangulation was missing or its area off (MeshOptions::check_planes).
  std::size_t planes_redone = 0;
  // Faces other than planes whose base triangulation failed and which OCCT's
  // other base algorithm triangulated at the same deviation and angles
  // (mitcad#8122); counted in `meshed`.
  std::size_t faces_redone = 0;
  // Faces other than planes that neither base algorithm triangulated as
  // asked and that were triangulated more coarsely
  // (MeshOptions::coarser_on_failure, mitcad#8122); counted in `meshed`.
  std::size_t faces_coarser = 0;
  // Faces whose triangulation had not ended abandon_seconds after the
  // meshing was stopped, and was abandoned (mesh_in_place, mitcad#846).
  std::size_t abandoned = 0;
  // Faces given up after MeshOptions::face_seconds (mitcad#3031), left
  // without a triangulation; not counted in `abandoned`.
  std::size_t overdue = 0;
  // Faces whose triangulation from before met the options but whose
  // boundary did not lie on their edges' points as the meshing cut them,
  // triangulated again (mitcad#3490, torn_edges); counted in `meshed`.
  std::size_t torn = 0;
  double build = 0.0;
  double edges = 0.0;
  double heal = 0.0;
  double check = 0.0;
  double triangulate = 0.0;
  double write = 0.0;
  double total = 0.0;
  // Faces meshed, by surface kind ("plane 7, cylinder 2").
  std::vector<std::pair<std::string, std::size_t>> meshed_by_surface;
  struct FaceTime {
    std::string surface;
    int wires = 0;
    int points = 0; // of its wires' discretized edges
    double milliseconds = 0.0;
    TopoDS_Face face; // as the mesher explored it
  };
  std::vector<FaceTime> slowest; // at most 5
  // Set before the meshing: every face's time in `every_face_time`, in no
  // particular order (a face triangulated, whether or not that succeeded;
  // mesh_compare.hpp, mitcad#644).
  bool every_face = false;
  std::vector<FaceTime> every_face_time;
  // One line: "faces=94 kept=0 meshed=94 failed=0 build=... ms; meshed
  // plane 3, cylinder 91; slowest plane wires=84 points=6060 412.3 ms, ...",
  // with "; planes redone 2", "; faces redone 1" and "; faces coarser 1" when any were, "; abandoned 1" when a face
  // was abandoned, "; overdue 1" when a face was given up for its time and
  // "; torn 1" when a face was triangulated again to meet its edges.
  std::string line() const;
};

// A surface kind's name in MeshReport's terms: "plane", "cylinder", "cone",
// "sphere", "torus", "bezier", "bspline", "revolution", "extrusion",
// "offset" or "other".
const char* surface_name(GeomAbs_SurfaceType type);

// Whether MITCAD_MESH_TRACE asks for a line per meshing (mitcad#635): the
// view's meshes made on the model's thread (app/framework/DisplayMeshes)
// and, on standard error, every meshing OCCT's presentations ask for
// ("mesh-trace: presentation ...": on the UI thread). Off by default.
bool mesh_tracing();

// How many faces the presentations' meshing algorithm (use_bounded_
// presentation_meshes) has triangulated in this process: a face the view
// had to mesh itself, on the UI thread, because no job meshed it as it
// draws it (tests, mitcad#635).
std::size_t presentation_faces_meshed();

// Triangulates the shape's own faces, as OCCT's viewer does, and keeps
// triangulations that meet the options (each face's deviation raised to its
// face_deviation_floor) and whose polygons are their edges' points as the
// meshing cuts the edges, so that neighbouring faces meet along every edge
// (torn_edges, mitcad#3490). For the shapes the 3D view shows: meshed where
// nothing else uses them (the model's worker thread, mitcad#398), the view
// then finds them meshed. Returns false when `range` was stopped (the faces
// meshed so far keep their triangulations); a mesh body is left as it is.
// `report` (optional) gets what the meshing did.
//
// A stop returns within about MeshOptions::abandon_seconds even when a face's
// triangulation does not end (mitcad#846: OCCT's algorithms test the stop
// between faces, and inside a face only in a part of the default
// insertion). With a range that can be stopped, the faces are triangulated
// on threads of the meshing's own, each on a private copy of its face,
// whose triangulation is moved into the face when it ends. Once stopped,
// the meshing waits that long for the faces under way; a face still not
// done is abandoned: its thread goes on in the background with what it
// needs, and its result is discarded when it ends, never written into the
// shape (MeshReport::abandoned, abandoned_faces). With such a range and
// MeshOptions::face_seconds, a face still under way after that long is
// given up the same way once the other faces are done, without a stop:
// the meshing returns as not stopped, the face without a triangulation
// (MeshReport::overdue, mitcad#3031), counted as failed in the meshing's
// status without its own flags being read, which its thread may still
// write (mitcad#3066). Without such a range, OCCT's thread
// pool as before.
//
// A face whose triangulation throws, whatever the exception (OCCT's, a
// standard one, any other), is left failed (MeshReport::failed) and the
// other faces are meshed (mitcad#936); when that was an allocation that
// failed (std::bad_alloc, OCCT's Standard_OutOfMemory), the meshing then
// throws Error "triangulation: out of memory" (so does triangulate's;
// mesh_all_in_place takes it as any exception of its joint meshing).
bool mesh_in_place(const TopoDS_Shape& shape, const MeshOptions& options,
                   const Message_ProgressRange& range = Message_ProgressRange(), MeshReport* report = nullptr);

// mesh_in_place for several shapes at once (the view's meshes of all the
// bodies of a job, mitcad#438): one meshing of all their faces, which OCCT
// spreads over every core, where mesh_in_place spreads only one shape's
// faces (a design of many small bodies used a core or two). Each face gets
// the triangulation mesh_in_place gives it; a face that several shapes
// share (a body's copy in another placement) is meshed once. With
// MeshOptions::size_deviation the shapes are meshed in one such meshing
// per deviation they mesh with (shape_deviation, whose steps are few), the
// finest first. Null shapes
// are skipped; a shape with a face without a surface is left as it is.
// When the joint meshing throws, the shapes it did not finish are meshed
// one by one and a shape OCCT fails on is left as it is. Returns how many
// shapes were meshed (or left as they are): all of them unless `range` was
// stopped, then those whose faces all have triangulations. `report`
// (optional) gets what the joint meshing did.
std::size_t mesh_all_in_place(const std::vector<TopoDS_Shape>& shapes, const MeshOptions& options,
                              const Message_ProgressRange& range = Message_ProgressRange(),
                              MeshReport* report = nullptr);

// Gives each face of `shape` that has no triangulation a copy of the
// triangulation of the same face among `donors`, with its edges' polygons
// (mitcad#635): a boolean's result keeps its operands' untouched faces as
// copies sharing their surfaces, curves and parameter curves, and the
// donors are the operands as the view shows them, meshed already. Same
// means on the same surface and location, with the same edges in the same
// order, each on the same curve and parameter curves over the same range
// between the same points; a face any of whose edges has no polygon on the
// donor's triangulation is not taken. The copy's nodes are moved from the
// donor face's frame into the face's (mitcad#1243: the same placement may
// be the face's location in one and the surface's in the other, as a
// prism's top and a boolean's rebuilt copy of it), and a copy that then
// does not lie on the face (triangulation_on_face) is not taken either:
// the meshing that follows meshes such a face. Nothing is kept between
// calls (no cache to invalidate): the donors are read, never written, and
// only the
// nodes, parameters and triangles are read (not the normals a presentation
// adds), so the view may draw them meanwhile; `shape` is written, and must
// be the caller's alone. The caller passes donors meshed with the options
// it meshes with (the view's display meshes): the meshing that follows
// keeps a reused face only when its deviation meets the options and its
// polygons are its edges' points as that meshing cuts them (mitcad#3490),
// as for any face meshed before. Returns how many faces were given one.
std::size_t reuse_triangulations(const TopoDS_Shape& shape, const std::vector<TopoDS_Shape>& donors);

// How many faces of `shape` are the same as a triangulated face of
// `donors`, as reuse_triangulations tells them (mitcad#6402): those it has
// not to mesh, whatever triangulations `shape` has itself. Only reads.
std::size_t reusable_faces(const TopoDS_Shape& shape, const std::vector<TopoDS_Shape>& donors);

// Whether the face has a triangulation that lies on it as the view places
// it (by the face's location): a sample of its nodes on the face's surface
// at their parameters, within twice the largest tolerance of the face, its
// edges and vertices (without parameters: inside the face's bounds so
// widened). False for a face without a triangulation, or one without
// triangles.
bool triangulation_on_face(const TopoDS_Face& face);

// Whether every face of the shape has a triangulation.
bool has_triangulation(const TopoDS_Shape& shape);

// How far apart (mm) two faces' nodes along an edge they share may lie and
// still be one boundary (same_boundary): the same point of the edge's
// discretization, moved into a face's frame and back.
constexpr double kBoundaryTolerance = 1e-7;

// The nodes of `polygon`, an edge's polygon on `triangulation` (a face's),
// placed by `location` (the face's, as BRep_Tool::Triangulation gives it)
// as the view places them, in the polygon's order.
std::vector<gp_Pnt> polygon_points(const Poly_Triangulation& triangulation, const Poly_PolygonOnTriangulation& polygon,
                                   const TopLoc_Location& location);

// Whether two faces' nodes along one edge are the same points, in the same
// order or the reverse, each within kBoundaryTolerance of the other's: the
// faces' triangles then meet along the edge.
bool same_boundary(const std::vector<gp_Pnt>& a, const std::vector<gp_Pnt>& b);

// How many edges of the shape its faces' triangulations do not meet along
// (mitcad#3490): an edge two of whose faces have polygons for it on their
// triangulations that are not the same points (same_boundary). The view
// shows a gap along such an edge, which a mesh made from all the faces at
// once (an export's) does not have. Faces without a triangulation or
// without a polygon for the edge, and degenerate edges, are not compared.
// None after mesh_in_place or mesh_all_in_place, whatever triangulations
// the faces had before (a face kept whose polygons are not its edges'
// points as the meshing cuts them is triangulated again), and none made by
// restore_triangulations (mesh_store.hpp). reuse_triangulations may give a
// face a donor's triangulation that its neighbour does not meet; the
// meshing that follows it triangulates one of them again.
std::size_t torn_edges(const TopoDS_Shape& shape);

// How far apart the curves of two edges are (the meshing asks it of the
// edges of a face whose polygons cross, mitcad#1568); 0 where they touch
// (no farther apart than twice the larger tolerance) and where it cannot
// be measured: a degenerate edge, one without a curve in space, one no
// longer than Precision::Confusion, a search that fails (mitcad#6833).
// Curves of very many smooth pieces are measured piece by piece, only the
// pieces whose boxes are near enough, so that no pair of edges holds up
// the meshing.
double edges_apart(const TopoDS_Edge& first, const TopoDS_Edge& second);

// Makes OCCT's presentations (StdPrs, AIS) mesh shapes with mesh_in_place's
// algorithm and `options` (BRepMesh_DiscretFactory's default algorithm, for
// the whole process): the drawer's deviation as linear_deflection (the
// shape's deviation by its size over it), the options' angles (not the
// drawer's, which draws its curves with it), each face's deviation raised
// to its floor for face_triangles and held within it as the options say;
// planes by the default insertion.
void use_bounded_presentation_meshes(const MeshOptions& options);

// Triangle and node count over the faces' triangulations.
struct MeshStats {
  std::size_t faces = 0;
  std::size_t triangles = 0;
  std::size_t nodes = 0;
};
MeshStats mesh_stats(const TopoDS_Shape& shape);

// A mesh body: one face that carries the triangulation and no surface.
// OCCT's viewer displays it like any other face.
TopoDS_Shape mesh_body(const occ::handle<Poly_Triangulation>& triangulation);

// True when the shape has faces and none of them has a surface.
bool is_mesh(const TopoDS_Shape& shape);

// A shape as one triangle mesh for 3D printing (3MF, mitcad#13): the
// vertices of all faces with those that coincide (within 1e-6 mm) merged,
// so the triangles of neighbouring faces share their vertices along the
// edges, and a closed solid gives a closed mesh; triangles that collapse
// in the merge (slivers at degenerate edges) are left out. Triangles are
// counter-clockwise seen from outside (a reversed face's are turned
// round). Millimetres, in the shape's own placement. `faces` gives each
// triangle's face (mitcad#2385): its index among the shape's faces
// (TopExp::MapShapes order, 0-based, as geometry::Shape numbers them), one
// per triangle; 0 for a mesh body's.
struct IndexedMesh {
  std::vector<std::array<double, 3>> vertices;
  std::vector<std::array<std::uint32_t, 3>> triangles;
  std::vector<std::uint32_t> faces;
};

// A face that a meshing left without a triangulation (mitcad#1568): its
// index among the shape's faces (TopExp::MapShapes order, 0-based, as
// geometry::Shape numbers them) and its surface's kind (surface_name). The
// message is "a face could not be triangulated: face <index> (<surface>)";
// a caller that knows the faces' names says which face it is instead
// (face_error_message).
class FaceError : public Error {
public:
  FaceError(int index, std::string surface);
  int index() const { return m_index; }
  const std::string& surface() const { return m_surface; }

private:
  int m_index;
  std::string m_surface;
};

// FaceError's message with `face` naming the face (its index or its names).
std::string face_error_message(const std::string& face, const std::string& surface);

// The FaceError of `face`, a face of `shape` (of a copy that triangulate
// made: the copy's faces are in the shape's order).
FaceError untriangulated_face(const TopoDS_Shape& shape, const TopoDS_Face& face);

// The shape triangulated with `options` on a copy (see triangulate); a
// mesh body's own triangles. Throws FaceError when a face has no
// triangulation, and Cancelled when `range` was stopped.
IndexedMesh indexed_mesh(const TopoDS_Shape& shape, const MeshOptions& options,
                         const Message_ProgressRange& range = Message_ProgressRange());

} // namespace mitcad::io
