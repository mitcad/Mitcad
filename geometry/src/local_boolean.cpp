// SPDX-License-Identifier: MIT
#include "local_boolean.hpp"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <limits>
#include <map>
#include <optional>
#include <set>
#include <stdexcept>
#include <utility>
#include <vector>

#include <BOPAlgo_Builder.hxx>
#include <BOPAlgo_PaveFiller.hxx>
#include <BOPTools_AlgoTools.hxx>
#include <BOPTools_AlgoTools3D.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomConvert_BSplineSurfaceToBezierSurface.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <IntTools_Context.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax1.hxx>
#include <gp_Lin.hxx>
#include <gp_XYZ.hxx>

#include "history.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

using EdgeFaces =
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// Below this many faces the ordinary boolean is as quick.
constexpr int kLocalFaces = 200;

// local_cut_faces(): a rod threaded over 125 mm has about 2000 faces.
std::atomic<int> g_local_cut_faces{2000};

// local_counts().
std::atomic<std::size_t> g_local{0};
std::atomic<std::size_t> g_tool_groups_by_point{0};
std::atomic<std::size_t> g_named{0};
std::atomic<std::size_t> g_tool_faces_left_out{0};
std::atomic<std::size_t> g_kept_near_other{0};
std::atomic<std::size_t> g_kept_crossing{0};
std::atomic<std::size_t> g_kept_unproven{0};
std::atomic<std::size_t> g_kept_unbounded{0};

// leave_out_clear_faces().
std::atomic<bool> g_leave_out_clear{true};

// Whether MITCAD_BOOLEAN_TRACE asks for a line per local boolean on
// standard error: the body's faces, the near ones and their edges, and the
// seconds of each phase (mitcad#3081: where a long thread's batches spend
// their time).
bool tracing() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_BOOLEAN_TRACE") != 0 || value == nullptr) {
      return false;
    }
    std::free(value);
    return true;
#else
    return std::getenv("MITCAD_BOOLEAN_TRACE") != nullptr;
#endif
  }();
  return on;
}

// The phases of one local boolean, written when it ends (tracing()).
class LocalTrace {
public:
  LocalTrace() : m_start(std::chrono::steady_clock::now()), m_last(m_start) {}
  void mark(const char* phase) {
    if (!tracing()) {
      return;
    }
    const auto now = std::chrono::steady_clock::now();
    m_line += " " + std::string(phase) + "=" + std::to_string(std::chrono::duration<double>(now - m_last).count());
    m_last = now;
  }
  void note(const std::string& text) {
    if (tracing()) {
      m_line += " " + text;
    }
  }
  ~LocalTrace() {
    if (tracing()) {
      mark("rest");
      const double total = std::chrono::duration<double>(std::chrono::steady_clock::now() - m_start).count();
      std::fprintf(stderr, "local-boolean-trace: total=%f%s\n", total, m_line.c_str());
    }
  }
  LocalTrace(const LocalTrace&) = delete;
  LocalTrace& operator=(const LocalTrace&) = delete;

private:
  std::chrono::steady_clock::time_point m_start;
  std::chrono::steady_clock::time_point m_last;
  std::string m_line;
};

std::vector<TopoDS_Shape> sub_shapes(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  std::vector<TopoDS_Shape> found;
  for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
    found.push_back(it.Current());
  }
  return found;
}

LocalResult ordinary(const Shape& body, const TopoDS_Shape& tool, LocalOperation operation,
                     const std::string& tool_name, bool edge_names) {
  std::vector<Shape::NamedFace> names;
  for (TopExp_Explorer f(tool, TopAbs_FACE); f.More(); f.Next()) {
    names.push_back({f.Current(), {tool_name}});
  }
  const Shape tool_shape(tool, names);
  BRepAlgoAPI_Cut cut;
  BRepAlgoAPI_Fuse fuse;
  BRepAlgoAPI_BooleanOperation& boolean =
      operation == LocalOperation::Cut ? static_cast<BRepAlgoAPI_BooleanOperation&>(cut) : fuse;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(body.occt());
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(tool);
  boolean.SetArguments(arguments);
  boolean.SetTools(tools);
  boolean.SetNonDestructive(true);
  // The face and edge pairs intersected on all cores, as the other booleans
  // do (boolean.cpp): a modelled thread's groove cut from a loft with a
  // hole took 7.5 s on one core, 1.0 s on all (mitcad#1796), the same
  // result.
  boolean.SetRunParallel(true);
  build(boolean);
  if (!boolean.IsDone() || boolean.HasErrors()) {
    trace_failed_boolean(boolean);
    throw std::runtime_error("the boolean operation failed");
  }
  FaceNamer namer(boolean.Shape());
  namer.carry(boolean, body);
  namer.carry(boolean, tool_shape);
  return {edge_names ? namer.shape() : namer.shape_with_face_names(), false};
}

// The tools' faces that cannot meet any near face of the body stay out of
// the intersection (mitcad#3167): each batch of a modelled thread's grooves
// is a sweep of about 125 turns, four faces a turn (the groove's root, its
// two flanks and its top), and every one of the 500 faces' boxes reaches
// the box of the rod's side, so the general fuse intersected each with the
// side, about 0.9 s of each batch's 1.3 s under load. Only the flanks cross
// the side: the root lies wholly inside its cylinder, the top wholly
// outside. Such a face is left as it is, as the general fuse leaves a face
// it finds no intersection on, and its edges, which then meet no near face
// either, are those of its neighbours' pieces; the classification and the
// result's shells are as before.

// The greatest tolerance of a face, its edges and its vertices.
double max_tolerance(const TopoDS_Shape& face) {
  double most = BRep_Tool::Tolerance(TopoDS::Face(face));
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    most = std::max(most, BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
  }
  for (TopExp_Explorer v(face, TopAbs_VERTEX); v.More(); v.Next()) {
    most = std::max(most, BRep_Tool::Tolerance(TopoDS::Vertex(v.Current())));
  }
  return most;
}

// A face's surface where it is located (BRep_Tool's copy for a located
// face), without the trimming of a rectangular trimmed surface.
occ::handle<Geom_Surface> surface_of(const TopoDS_Face& face) {
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  while (const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
             occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
    surface = trimmed->BasisSurface();
  }
  return surface;
}

// A near face of the body: its box and tolerance, and where it lies on a
// cylinder, the cylinder's axis and radius.
struct NearFace {
  Bnd_Box box;
  double tolerance = 0.0;
  bool cylinder = false;
  gp_Ax1 axis;
  double radius = 0.0;
};

NearFace near_face_of(const TopoDS_Shape& face) {
  NearFace nearby;
  BRepBndLib::Add(face, nearby.box, false);
  nearby.tolerance = max_tolerance(face);
  if (const occ::handle<Geom_CylindricalSurface> cylinder =
          occ::down_cast<Geom_CylindricalSurface>(surface_of(TopoDS::Face(face)))) {
    nearby.cylinder = true;
    nearby.axis = cylinder->Axis();
    nearby.radius = cylinder->Radius();
  }
  return nearby;
}

// The distances from `line` of the points of a face (its box `box`) on a
// cylinder whose axis runs along the line, as the least and the greatest;
// false where its axis is not the line's.
bool coaxial_radii(const Geom_CylindricalSurface& cylinder, const gp_Lin& line, const Bnd_Box& box, double& least,
                   double& most) {
  constexpr double kHalfTurn = 3.14159265358979323846;
  const gp_Ax1 axis = cylinder.Axis();
  const double angle = axis.Direction().Angle(line.Direction());
  const double tilt = std::min(angle, kHalfTurn - angle);
  if (tilt > 1.0e-9 || box.IsVoid()) {
    return false;
  }
  // (Its axis off the line by `off` where it starts, and tilted away by
  // `tilt` over the farthest the face's points lie along it from there.)
  const double reach = axis.Location().Distance(box.CornerMin()) + std::sqrt(box.SquareExtent());
  const double off = line.Distance(axis.Location()) + tilt * reach;
  least = cylinder.Radius() - off;
  most = cylinder.Radius() + off;
  return true;
}

// Whether every point of a face lies nearer to `line` than `limit`: a
// B-spline or Bezier surface lies within the convex hull of its poles, and
// the distance from a line is greatest over a convex hull at one of its
// corners, so the farthest pole bounds the surface's points.
template <class Poles>
double farthest(const Poles& poles, const gp_Lin& line) {
  double most = 0.0;
  for (int i = poles.LowerRow(); i <= poles.UpperRow(); ++i) {
    for (int j = poles.LowerCol(); j <= poles.UpperCol(); ++j) {
      most = std::max(most, line.Distance(poles(i, j)));
    }
  }
  return most;
}

// A bound below the distances from `line` of the points of a Bezier patch
// with these poles: the patch lies within the poles' convex hull, and so
// within the half-space of the points whose part across the line, along
// the direction from the line to the poles' middle, is at least the least
// such part of a pole (0 where that is not positive).
template <class Poles>
double nearest_bound(const Poles& poles, const gp_Lin& line) {
  const gp_XYZ origin = line.Location().XYZ();
  const gp_XYZ along = line.Direction().XYZ();
  const auto across = [&](const gp_Pnt& p) {
    const gp_XYZ d = p.XYZ() - origin;
    return d - along * d.Dot(along);
  };
  gp_XYZ middle(0.0, 0.0, 0.0);
  for (int i = poles.LowerRow(); i <= poles.UpperRow(); ++i) {
    for (int j = poles.LowerCol(); j <= poles.UpperCol(); ++j) {
      middle += across(poles(i, j));
    }
  }
  const double length = middle.Modulus();
  if (length <= Precision::Confusion()) {
    return 0.0;
  }
  const gp_XYZ toward = middle / length;
  double least = std::numeric_limits<double>::infinity();
  for (int i = poles.LowerRow(); i <= poles.UpperRow(); ++i) {
    for (int j = poles.LowerCol(); j <= poles.UpperCol(); ++j) {
      least = std::min(least, across(poles(i, j)).Dot(toward));
    }
  }
  return std::max(0.0, least);
}

// What radially_clear finds of a face.
enum class Radial {
  // Wholly inside or wholly outside.
  Clear,
  // Points of it on both sides (it crosses the cylinder, or may).
  Crosses,
  // On one side at the points tried, but the bounds do not show it.
  Unproven,
  // A surface whose points it cannot bound (not a B-spline, a Bezier or
  // a cylinder along the line), or a face reaching past its surface's
  // bounds.
  Unbounded,
};

// The pieces each direction of a face's part of a B-spline surface is cut
// into for the bounds (radially_clear): a sweep's surface spans a whole
// turn of the helix in a few spans of high degree, whose poles lie far
// off the surface (the farthest pole of a groove's root, at 0.36 mm from
// the axis, lay outside the rod's side at 0.49 mm, mitcad#3167); the poles
// of a 32nd of a turn lie within 0.5 % of the radius, and its Bezier
// patch's bound from below at 99.5 % of it.
constexpr int kBoundPieces = 32;

// Whether every point of `face` (on `surface`) lies nearer to `line` than
// `inside`, or every one farther from it than `outside`: bounds from the
// poles of a B-spline surface with knots inserted kBoundPieces apart over
// the face's parameters in each curved direction (farthest over them all
// from above, nearest_bound over its Bezier patches from below), or a
// cylinder's radius along the line. A
// face with points on both sides at a few parameters (a groove's flank,
// which crosses the side) is not bounded.
Radial radially_clear(const TopoDS_Face& face, const occ::handle<Geom_Surface>& surface, const Bnd_Box& box,
                      const gp_Lin& line, double inside, double outside) {
  if (const occ::handle<Geom_CylindricalSurface> cylinder = occ::down_cast<Geom_CylindricalSurface>(surface)) {
    double least = 0.0;
    double most = 0.0;
    if (!coaxial_radii(*cylinder, line, box, least, most)) {
      return Radial::Unbounded;
    }
    return most < inside || least > outside ? Radial::Clear : Radial::Crosses;
  }
  if (const occ::handle<Geom_BezierSurface> bezier = occ::down_cast<Geom_BezierSurface>(surface)) {
    const auto& poles = bezier->Poles();
    return farthest(poles, line) < inside || nearest_bound(poles, line) > outside ? Radial::Clear
                                                                                    : Radial::Unproven;
  }
  const occ::handle<Geom_BSplineSurface> spline = occ::down_cast<Geom_BSplineSurface>(surface);
  if (spline.IsNull()) {
    return Radial::Unbounded;
  }
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  double su0 = 0.0;
  double su1 = 0.0;
  double sv0 = 0.0;
  double sv1 = 0.0;
  spline->Bounds(su0, su1, sv0, sv1);
  if (!(u0 < u1 && v0 < v1) || u0 < su0 || u1 > su1 || v0 < sv0 || v1 > sv1) {
    return Radial::Unbounded;
  }
  // Which side it may lie on, by points of the surface over the face's
  // parameters.
  constexpr int kSamples = 6;
  bool in = true;
  bool out = true;
  for (int a = 0; a <= kSamples && (in || out); ++a) {
    for (int b = 0; b <= kSamples && (in || out); ++b) {
      const double distance =
          line.Distance(spline->Value(u0 + (u1 - u0) * a / kSamples, v0 + (v1 - v0) * b / kSamples));
      in = in && distance < inside;
      out = out && distance > outside;
    }
  }
  if (!in && !out) {
    return Radial::Crosses;
  }
  // The face's part in small patches: knots inserted kBoundPieces apart
  // in each direction of a degree above one.
  const occ::handle<Geom_BSplineSurface> fine = occ::down_cast<Geom_BSplineSurface>(spline->Copy());
  for (int k = 1; k < kBoundPieces; ++k) {
    if (fine->UDegree() > 1) {
      fine->InsertUKnot(u0 + (u1 - u0) * k / kBoundPieces, 1, Precision::PConfusion(), false);
    }
    if (fine->VDegree() > 1) {
      fine->InsertVKnot(v0 + (v1 - v0) * k / kBoundPieces, 1, Precision::PConfusion(), false);
    }
  }
  if (in) {
    // (The whole surface lies within the convex hull of the poles, which
    // the inserted knots have brought near it: the farthest bounds it.)
    return farthest(fine->Poles(), line) < inside ? Radial::Clear : Radial::Unproven;
  }
  GeomConvert_BSplineSurfaceToBezierSurface patches(fine, u0, u1, v0, v1, Precision::PConfusion());
  for (int i = 1; i <= patches.NbUPatches(); ++i) {
    for (int j = 1; j <= patches.NbVPatches(); ++j) {
      if (nearest_bound(patches.Patch(i, j)->Poles(), line) <= outside) {
        return Radial::Unproven;
      }
    }
  }
  return Radial::Clear;
}

// Why the tools' faces of a local boolean went into the intersection
// (meets_no_near_face), for the trace: a near face not on a cylinder
// within its box, or at a near cylinder what radially_clear found.
struct ClearTally {
  std::size_t near_other = 0;
  std::size_t crossing = 0;
  std::size_t unproven = 0;
  std::size_t unbounded = 0;
};

// Whether a tool's face can meet none of the near faces: its box apart
// from each one's, or, where a near face lies on a cylinder, the face
// wholly inside or wholly outside that cylinder (radially_clear), with the
// faces' tolerances to spare. Where it can, `tally` counts why.
bool meets_no_near_face(const TopoDS_Shape& face, const std::vector<NearFace>& near_faces, ClearTally& tally) {
  Bnd_Box box;
  BRepBndLib::Add(face, box, false);
  box.Enlarge(Precision::Confusion());
  double tolerance = -1.0;
  occ::handle<Geom_Surface> surface;
  for (const NearFace& nearby : near_faces) {
    if (box.IsOut(nearby.box)) {
      continue;
    }
    if (!nearby.cylinder) {
      ++tally.near_other;
      return false;
    }
    if (tolerance < 0.0) {
      tolerance = max_tolerance(face);
      surface = surface_of(TopoDS::Face(face));
    }
    const double spare = tolerance + nearby.tolerance + Precision::Confusion();
    Radial found = Radial::Unbounded;
    try {
      found = radially_clear(TopoDS::Face(face), surface, box, gp_Lin(nearby.axis), nearby.radius - spare,
                             nearby.radius + spare);
    } catch (const Standard_Failure&) {
      found = Radial::Unbounded;
    }
    switch (found) {
    case Radial::Clear:
      continue;
    case Radial::Crosses:
      ++tally.crossing;
      return false;
    case Radial::Unproven:
      ++tally.unproven;
      return false;
    case Radial::Unbounded:
      ++tally.unbounded;
      return false;
    }
  }
  return true;
}

// A piece of a face after the general fuse, oriented as the face it comes
// from is in its solid.
struct Piece {
  TopoDS_Face face;
  // The face of the body it comes from (an index into the body's faces),
  // or -1 for a face of the tool.
  int origin = -1;
  // The tool's piece that is the same face (a face of both), or -1.
  int same = -1;
  // Which group of pieces it belongs to (connected without crossing a
  // section edge).
  int group = -1;
  // The tool a piece of a tool's face comes from (an index into the
  // tools), or -1 for the body's.
  int tool = -1;
  // The tool's face it comes from (null for the body's).
  TopoDS_Shape source;
};

// A piece the result keeps, with where it comes from (Piece's origin, tool
// and source).
struct Kept {
  TopoDS_Shape face;
  int origin = -1;
  int tool = -1;
  TopoDS_Shape source;
};

// What local() gives besides its result, where asked (local_boolean_named).
struct LocalExtras {
  // Number the pieces of split names (FaceNamer::finish).
  bool finish = false;
  // The faces of the result that are not the body's as they were.
  std::vector<TopoDS_Shape> changed;
  // The pieces of the tools' faces the result keeps.
  std::size_t tool_pieces = 0;
  // Take a body of any size, however many of its faces are near the tools
  // (local_boolean_pieces: the work saved is that of the tool's copies).
  bool any_size = false;
  // `changed` with the body's face each piece comes from (-1: a tool's).
  std::vector<LocalPiece> made;
  // The body's near faces (their indices) the result does not hold as they
  // were, and those it does.
  std::vector<int> taken;
  std::vector<int> near_kept;
};

// Pieces connected through edges that are not section edges have the same
// state: groups of them, by union-find.
struct Groups {
  std::vector<int> parent;
  int find(int i) {
    while (parent[static_cast<std::size_t>(i)] != i) {
      parent[static_cast<std::size_t>(i)] = parent[static_cast<std::size_t>(parent[static_cast<std::size_t>(i)])];
      i = parent[static_cast<std::size_t>(i)];
    }
    return i;
  }
  void join(int a, int b) {
    a = find(a);
    b = find(b);
    if (a != b) {
      parent[static_cast<std::size_t>(a)] = b;
    }
  }
};

enum class State { Unknown, In, Out };

std::optional<LocalResult> local(const Shape& body, const std::vector<NamedTool>& tools, LocalOperation operation,
                                 bool edge_names = true, LocalExtras* extras = nullptr) {
  LocalTrace trace;
  const std::vector<TopoDS_Shape> solids = sub_shapes(body.occt(), TopAbs_SOLID);
  if (solids.size() != 1) {
    trace.note("whole=body-solids=" + std::to_string(solids.size()));
    return std::nullopt;
  }
  const TopoDS_Solid solid = TopoDS::Solid(solids.front());
  // One solid per tool: several could touch or overlap, which the
  // classification below does not take.
  std::vector<TopoDS_Shape> tool_solids;
  for (const NamedTool& tool : tools) {
    const std::vector<TopoDS_Shape> own = sub_shapes(tool.shape, TopAbs_SOLID);
    if (own.size() != 1) {
      trace.note("whole=tool-solids=" + std::to_string(own.size()));
      return std::nullopt;
    }
    tool_solids.push_back(own.front());
  }
  ShapeMap body_faces;
  TopExp::MapShapes(body.occt(), TopAbs_FACE, body_faces);
  const bool any_size = extras != nullptr && extras->any_size;
  if (body_faces.Extent() < kLocalFaces && !any_size) {
    trace.note("whole=few-faces");
    return std::nullopt;
  }

  // Whether the ordinary boolean would take the body were it not for
  // `any_size` (with the check of the near faces below).
  bool small_body = body_faces.Extent() < kLocalFaces;

  // The tools' boxes; several tools only apart from each other (so no two
  // touch or overlap).
  std::vector<Bnd_Box> tool_boxes;
  for (const NamedTool& tool : tools) {
    const Bnd_Box tool_box = local_tool_box(tool.shape);
    for (const Bnd_Box& other : tool_boxes) {
      if (!tool_box.IsOut(other)) {
        trace.note("whole=tools-meet");
        return std::nullopt;
      }
    }
    tool_boxes.push_back(tool_box);
  }
  // The near faces: those whose boxes reach a tool's.
  std::vector<TopoDS_Shape> near_faces;
  std::vector<TopoDS_Shape> far_faces;
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(f.Current(), box, false);
    const bool out = std::all_of(tool_boxes.begin(), tool_boxes.end(),
                                 [&](const Bnd_Box& tool_box) { return box.IsOut(tool_box); });
    (out ? far_faces : near_faces).push_back(f.Current());
  }
  small_body = small_body || 2 * near_faces.size() > static_cast<std::size_t>(body_faces.Extent());
  if (near_faces.empty() || (!any_size && small_body)) {
    trace.note("whole=near=" + std::to_string(near_faces.size()) + "-of-" + std::to_string(body_faces.Extent()));
    return std::nullopt;
  }
  if (tracing()) {
    // The near faces' edges, and the most of any one of them.
    int edges = 0;
    int most = 0;
    for (const TopoDS_Shape& face : near_faces) {
      ShapeMap own;
      TopExp::MapShapes(face, TopAbs_EDGE, own);
      edges += own.Extent();
      most = std::max(most, own.Extent());
    }
    trace.note("faces=" + std::to_string(body_faces.Extent()) + " near=" + std::to_string(near_faces.size()) +
               " near-edges=" + std::to_string(edges) + " most-edges=" + std::to_string(most));
  }
  trace.mark("boxes");

  // Split the near faces and the tools' faces by each other: their
  // intersections, then the pieces (the general fuse in its two steps, so
  // that the trace tells their times apart). Each tool goes in as its
  // faces, not its solid (mitcad#3167): only the pieces of the faces are
  // used here (their states come from the faces around them, or a point in
  // the tool's own solid below), and a solid argument has the general fuse
  // build its split solid besides, classifying the other arguments' pieces
  // in it and joining the tool's pieces of a thread's batch, hundreds of
  // them, into shells. The faces are split alike either way.
  // The tools' faces that cannot meet a near face stay out of it
  // (meets_no_near_face, mitcad#3167); a tool none of whose faces meets
  // one goes in whole, as before.
  std::vector<NearFace> near_info;
  if (g_leave_out_clear.load()) {
    for (const TopoDS_Shape& face : near_faces) {
      near_info.push_back(near_face_of(face));
    }
  }
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(compound_of(near_faces));
  std::size_t left_out = 0;
  ClearTally tally;
  for (const NamedTool& tool : tools) {
    const std::vector<TopoDS_Shape> all = sub_shapes(tool.shape, TopAbs_FACE);
    std::vector<TopoDS_Shape> meeting;
    for (const TopoDS_Shape& face : all) {
      if (near_info.empty() || !meets_no_near_face(face, near_info, tally)) {
        meeting.push_back(face);
      }
    }
    if (meeting.empty()) {
      meeting = all;
    }
    left_out += all.size() - meeting.size();
    arguments.Append(compound_of(meeting));
  }
  g_tool_faces_left_out += left_out;
  g_kept_near_other += tally.near_other;
  g_kept_crossing += tally.crossing;
  g_kept_unproven += tally.unproven;
  g_kept_unbounded += tally.unbounded;
  if (tracing()) {
    // (Why the others went in: a near face not on a cylinder in their box,
    // or at a near cylinder points on both sides, the bounds not showing
    // a side, a surface without bounds.)
    const auto cylinders = std::count_if(near_info.begin(), near_info.end(),
                                         [](const NearFace& nearby) { return nearby.cylinder; });
    trace.note("left-out=" + std::to_string(left_out) + " near-cylinders=" + std::to_string(cylinders) +
               " kept-near-other=" + std::to_string(tally.near_other) +
               " kept-crossing=" + std::to_string(tally.crossing) +
               " kept-unproven=" + std::to_string(tally.unproven) +
               " kept-unbounded=" + std::to_string(tally.unbounded));
  }
  trace.mark("clear");
  BOPAlgo_PaveFiller filler;
  filler.SetArguments(arguments);
  filler.SetNonDestructive(true);
  filler.SetRunParallel(true);
  interruptible([&](const Message_ProgressRange& range) { filler.Perform(range); });
  if (filler.HasErrors()) {
    trace.note("whole=intersection-failed");
    return std::nullopt;
  }
  trace.mark("intersect");
  BOPAlgo_Builder fuse;
  fuse.SetArguments(arguments);
  fuse.SetNonDestructive(true);
  fuse.SetRunParallel(true);
  interruptible([&](const Message_ProgressRange& range) { fuse.PerformWithFiller(filler, range); });
  if (fuse.HasErrors()) {
    trace.note("whole=fuse-failed");
    return std::nullopt;
  }
  trace.mark("split");
  const occ::handle<IntTools_Context> context = fuse.Context();

  // The pieces, oriented as their faces.
  std::vector<Piece> pieces;
  ShapeMap body_pieces;
  const auto images = [&](const TopoDS_Shape& face) {
    std::vector<TopoDS_Face> found;
    const NCollection_List<TopoDS_Shape>& modified = fuse.Modified(face);
    if (modified.IsEmpty()) {
      found.push_back(TopoDS::Face(face));
      return found;
    }
    for (const TopoDS_Shape& image : modified) {
      TopoDS_Face piece = TopoDS::Face(image);
      piece.Orientation(face.Orientation());
      if (BOPTools_AlgoTools::IsSplitToReverse(piece, TopoDS::Face(face), context)) {
        piece.Reverse();
      }
      found.push_back(piece);
    }
    return found;
  };
  for (const TopoDS_Shape& face : near_faces) {
    for (const TopoDS_Face& piece : images(face)) {
      body_pieces.Add(piece);
      pieces.push_back({piece, body_faces.FindIndex(face) - 1, -1, -1, -1, TopoDS_Shape()});
    }
  }
  const std::size_t first_tool = pieces.size();
  for (std::size_t t = 0; t < tools.size(); ++t) {
    for (TopExp_Explorer f(tools[t].shape, TopAbs_FACE); f.More(); f.Next()) {
      for (const TopoDS_Face& piece : images(f.Current())) {
        const int index = body_pieces.FindIndex(piece);
        if (index > 0) {
          // A face of both: the body's piece stands for it.
          pieces[static_cast<std::size_t>(index - 1)].same = static_cast<int>(pieces.size());
        }
        pieces.push_back({piece, -1, index > 0 ? index - 1 : -1, -1, static_cast<int>(t), f.Current()});
      }
    }
  }

  // Section edges: those of both a body piece and a tool piece.
  EdgeFaces body_edges;
  EdgeFaces tool_edges;
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    EdgeFaces& edges = i < first_tool ? body_edges : tool_edges;
    for (TopExp_Explorer e(pieces[i].face, TopAbs_EDGE); e.More(); e.Next()) {
      NCollection_List<TopoDS_Shape> none;
      const int index = edges.Contains(e.Current()) ? edges.FindIndex(e.Current()) : edges.Add(e.Current(), none);
      edges.ChangeFromIndex(index).Append(pieces[i].face);
    }
  }
  const auto section = [&](const TopoDS_Shape& edge) {
    return body_edges.Contains(edge) && tool_edges.Contains(edge);
  };

  // Group the pieces of each side: across edges that are not section
  // edges, within the body's pieces and within the tool's.
  Groups groups;
  groups.parent.resize(pieces.size());
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    groups.parent[i] = static_cast<int>(i);
  }
  // The piece of a face: the body's where it is a face of both sides.
  ShapeMap piece_faces;
  std::vector<int> piece_of;
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    if (piece_faces.Add(pieces[i].face) > static_cast<int>(piece_of.size())) {
      piece_of.push_back(static_cast<int>(i));
    }
  }
  const auto piece_at = [&](const TopoDS_Shape& face) {
    return piece_of[static_cast<std::size_t>(piece_faces.FindIndex(face) - 1)];
  };
  const auto index_of = [&](const TopoDS_Shape& face, bool tool_side) {
    // Pieces of both sides are the same face: pick the side's own.
    const int index = piece_at(face);
    if (tool_side && pieces[static_cast<std::size_t>(index)].same >= 0) {
      return pieces[static_cast<std::size_t>(index)].same;
    }
    return index;
  };
  for (const EdgeFaces* edges : {&body_edges, &tool_edges}) {
    const bool tool_side = edges == &tool_edges;
    for (int k = 1; k <= edges->Extent(); ++k) {
      if (section(edges->FindKey(k)) || BRep_Tool::Degenerated(TopoDS::Edge(edges->FindKey(k)))) {
        continue;
      }
      const NCollection_List<TopoDS_Shape>& faces = edges->FindFromIndex(k);
      const int a = index_of(faces.First(), tool_side);
      for (const TopoDS_Shape& face : faces) {
        groups.join(a, index_of(face, tool_side));
      }
    }
  }
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    pieces[i].group = groups.find(static_cast<int>(i));
  }
  trace.note("pieces=" + std::to_string(pieces.size()));
  trace.mark("groups");

  // Body pieces joined to a far face through an edge that is not split
  // are outside the tool (the far faces lie away from it).
  std::map<int, State> states;
  {
    ShapeMap far_edges;
    for (const TopoDS_Shape& face : far_faces) {
      TopExp::MapShapes(face, TopAbs_EDGE, far_edges);
    }
    for (std::size_t i = 0; i < first_tool; ++i) {
      if (pieces[i].same >= 0) {
        continue;
      }
      for (TopExp_Explorer e(pieces[i].face, TopAbs_EDGE); e.More(); e.Next()) {
        if (far_edges.Contains(e.Current()) && !section(e.Current())) {
          states[pieces[i].group] = State::Out;
          break;
        }
      }
    }
  }

  // Each other group by the faces of the other side at a section edge of
  // any of its pieces (the method of angles), else by a point inside it
  // (mitcad#3081: a point of a tool's piece is classified in the whole
  // body, a ray through all its faces; on a long thread's batches that
  // took a minute a batch, where the group's other pieces had section
  // edges the angles decide).
  std::vector<TopoDS_Solid> solids_of_tools;
  for (const TopoDS_Shape& s : tool_solids) {
    solids_of_tools.push_back(TopoDS::Solid(s));
  }
  const auto by_angles = [&](std::size_t i) -> State {
    const Piece& piece = pieces[i];
    const bool tool_side = i >= first_tool;
    EdgeFaces& other = tool_side ? body_edges : tool_edges;
    for (TopExp_Explorer e(piece.face, TopAbs_EDGE); e.More(); e.Next()) {
      if (!section(e.Current()) || BRep_Tool::Degenerated(TopoDS::Edge(e.Current()))) {
        continue;
      }
      NCollection_List<TopoDS_Shape> around = other.FindFromKey(e.Current());
      // Where a face of both sides meets the edge the faces around it can
      // lie in one surface, and the angles tell nothing.
      NCollection_List<TopoDS_Shape> faces;
      bool shared = false;
      for (const TopoDS_Shape& face : around) {
        shared = shared || pieces[static_cast<std::size_t>(piece_at(face))].same >= 0;
        faces.Append(face);
      }
      if (shared || piece.same >= 0 || faces.Extent() < 2) {
        continue;
      }
      const int in = BOPTools_AlgoTools::IsInternalFace(piece.face, TopoDS::Edge(e.Current()), faces, context);
      if (in != 2) {
        return in == 1 ? State::In : State::Out;
      }
    }
    return State::Unknown;
  };
  // By a point inside the piece.
  int points = 0;
  const auto by_point = [&](std::size_t i) -> State {
    const Piece& piece = pieces[i];
    const bool tool_side = i >= first_tool;
    ++points;
    gp_Pnt point;
    gp_Pnt2d uv;
    if (BOPTools_AlgoTools3D::PointInFace(piece.face, point, uv, context) != 0) {
      return State::Unknown;
    }
    const auto state_in = [&](const TopoDS_Solid& s) {
      const TopAbs_State state = BOPTools_AlgoTools::ComputeState(point, s, Precision::Confusion(), context);
      return state == TopAbs_IN ? State::In : state == TopAbs_OUT ? State::Out : State::Unknown;
    };
    if (tool_side) {
      return state_in(solid);
    }
    State result = State::Out;
    for (const TopoDS_Solid& t : solids_of_tools) {
      const State state = state_in(t);
      if (state == State::In) {
        return State::In;
      }
      if (state == State::Unknown) {
        result = State::Unknown;
      }
    }
    return result;
  };
  // The pieces of each group still to classify, in their order.
  std::size_t tool_points = 0;
  std::map<int, std::vector<std::size_t>> members;
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    if (pieces[i].same < 0 && states.count(pieces[i].group) == 0) {
      members[pieces[i].group].push_back(i);
    }
  }
  for (const auto& [group, list] : members) {
    State state = State::Unknown;
    for (const std::size_t i : list) {
      state = by_angles(i);
      if (state != State::Unknown) {
        break;
      }
    }
    if (state == State::Unknown) {
      tool_points += list.front() >= first_tool ? std::size_t{1} : std::size_t{0};
      state = by_point(list.front());
    }
    if (state == State::Unknown) {
      trace.note("whole=unclassified");
      return std::nullopt;
    }
    states[group] = state;
  }
  trace.note("groups=" + std::to_string(members.size()) + " points=" + std::to_string(points));
  trace.mark("classify");

  // The pieces the result keeps.
  const bool cut = operation == LocalOperation::Cut;
  std::vector<TopoDS_Shape> kept;
  std::vector<Kept> kept_origins;
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    const Piece& piece = pieces[i];
    const bool tool_side = i >= first_tool;
    if (piece.same >= 0) {
      if (tool_side) {
        continue;
      }
      // A face of both: kept once where the solids lie on opposite sides
      // of it (a cut) or on the same side (a fuse).
      const bool same_side =
          piece.face.Orientation() == pieces[static_cast<std::size_t>(piece.same)].face.Orientation();
      if (same_side != cut) {
        // (The ordinary boolean gives such a face the names of both, this
        // one the body's: a body that only `any_size` brought here is left
        // to the ordinary one, whose names its references hold. A boss's
        // grooves that end on the block's top made such faces, mitcad#6079.)
        if (any_size && small_body) {
          trace.note("whole=face-of-both");
          return std::nullopt;
        }
        kept.push_back(piece.face);
        kept_origins.push_back({piece.face, piece.origin, -1, TopoDS_Shape()});
      }
      continue;
    }
    const State state = states.at(piece.group);
    if (!tool_side) {
      if (state == State::Out) {
        kept.push_back(piece.face);
        kept_origins.push_back({piece.face, piece.origin, -1, TopoDS_Shape()});
      }
    } else if ((state == State::In) == cut) {
      kept.push_back(cut ? piece.face.Reversed() : TopoDS_Shape(piece.face));
      kept_origins.push_back({kept.back(), -1, piece.tool, piece.source});
    }
  }

  // The shells: the far faces as they are and the kept pieces, in as many
  // shells as the body had (a hollow body's cavities, mitcad#3081), each
  // with the faces of one shell of the body.
  std::vector<TopoDS_Shape> faces = far_faces;
  faces.insert(faces.end(), kept.begin(), kept.end());
  // Closed and consistently oriented: every edge has one face on each side.
  // In pieces each holding faces of one shell of the body, a piece for
  // each: a result that falls apart (a piece of the tools' faces only, or
  // two of one shell) or joins two shells is not a solid of this kind.
  Groups connected;
  connected.parent.resize(faces.size());
  for (std::size_t i = 0; i < faces.size(); ++i) {
    connected.parent[i] = static_cast<int>(i);
  }
  {
    EdgeFaces edges;
    for (std::size_t i = 0; i < faces.size(); ++i) {
      for (TopExp_Explorer e(faces[i], TopAbs_EDGE); e.More(); e.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
        if (BRep_Tool::Degenerated(edge)) {
          continue;
        }
        if (edge.Orientation() != TopAbs_FORWARD && edge.Orientation() != TopAbs_REVERSED) {
          trace.note("whole=edge-orientation");
          return std::nullopt;
        }
        NCollection_List<TopoDS_Shape> none;
        const int index = edges.Contains(edge) ? edges.FindIndex(edge) : edges.Add(edge, none);
        TopoDS_Shape tagged = faces[i];
        // The face's number in the orientation of its use of the edge.
        tagged.Orientation(edge.Orientation());
        edges.ChangeFromIndex(index).Append(tagged);
      }
    }
    ShapeMap face_index;
    for (const TopoDS_Shape& face : faces) {
      face_index.Add(face);
    }
    for (int k = 1; k <= edges.Extent(); ++k) {
      const NCollection_List<TopoDS_Shape>& around = edges.FindFromIndex(k);
      int forward = 0;
      int reversed = 0;
      for (const TopoDS_Shape& use : around) {
        (use.Orientation() == TopAbs_FORWARD ? forward : reversed) += 1;
      }
      if (forward != 1 || reversed != 1) {
        trace.note("whole=open-shell");
        return std::nullopt;
      }
      connected.join(face_index.FindIndex(around.First()) - 1, face_index.FindIndex(around.Last()) - 1);
    }
  }
  // The body's shell of each piece, by the faces of the body in it (the
  // far faces and the body's kept pieces, from their faces).
  const std::vector<TopoDS_Shape> body_shells = sub_shapes(solid, TopAbs_SHELL);
  std::vector<ShapeMap> shell_faces(body_shells.size());
  for (std::size_t k = 0; k < body_shells.size(); ++k) {
    TopExp::MapShapes(body_shells[k], TopAbs_FACE, shell_faces[k]);
  }
  const auto shell_of = [&](const TopoDS_Shape& face) {
    for (std::size_t k = 0; k < body_shells.size(); ++k) {
      if (shell_faces[k].Contains(face)) {
        return static_cast<int>(k);
      }
    }
    return -1;
  };
  // A piece may hold faces of several of the body's shells: the tools
  // opened a cavity to the outside or to another cavity (mitcad#3167: the
  // last batch of a thread on a hollow body went through the whole body
  // for that), and the joined shells are one shell of the result. Each of
  // the body's shells must still lie in one piece: a shell in two pieces is
  // the solid cut apart.
  std::map<int, std::set<int>> shells_of_piece;
  std::map<int, std::set<int>> pieces_of_shell;
  for (std::size_t i = 0; i < faces.size(); ++i) {
    const int origin = i < far_faces.size() ? -2 : kept_origins[i - far_faces.size()].origin;
    if (origin == -1) {
      continue;
    }
    const int of = shell_of(origin == -2 ? far_faces[i] : body_faces(origin + 1));
    const int piece = connected.find(static_cast<int>(i));
    if (of < 0) {
      trace.note("whole=face-of-no-shell");
      return std::nullopt;
    }
    shells_of_piece[piece].insert(of);
    pieces_of_shell[of].insert(piece);
  }
  bool apart = pieces_of_shell.size() != body_shells.size();
  for (const auto& [of, pieces_of] : pieces_of_shell) {
    apart = apart || pieces_of.size() != 1;
  }
  for (std::size_t i = 0; i < faces.size() && !apart; ++i) {
    apart = shells_of_piece.count(connected.find(static_cast<int>(i))) == 0;
  }
  if (apart) {
    trace.note("whole=apart");
    return std::nullopt;
  }
  if (shells_of_piece.size() < body_shells.size()) {
    trace.note("shells-joined=" + std::to_string(body_shells.size()) + "-to-" +
               std::to_string(shells_of_piece.size()));
  }
  // The pieces in the order of the body's shells (each by the first shell
  // it holds: the outer shell's piece stays first).
  std::vector<int> shell_pieces;
  for (const auto& [of, pieces_of] : pieces_of_shell) {
    const int piece = *pieces_of.begin();
    if (*shells_of_piece.at(piece).begin() == of) {
      shell_pieces.push_back(piece);
    }
  }
  trace.mark("shell");
  BRep_Builder builder;
  TopoDS_Solid result_solid;
  builder.MakeSolid(result_solid);
  for (const int piece : shell_pieces) {
    TopoDS_Shell shell;
    builder.MakeShell(shell);
    for (std::size_t i = 0; i < faces.size(); ++i) {
      if (connected.find(static_cast<int>(i)) == piece) {
        builder.Add(shell, faces[i]);
      }
    }
    shell.Closed(true);
    builder.Add(result_solid, shell);
  }
  const TopoDS_Compound result = compound_of({result_solid});

  // Names: the far faces and the body's pieces carry their faces' names,
  // the tools' pieces get their tool's.
  FaceNamer namer(result);
  for (const TopoDS_Shape& face : far_faces) {
    const int index = body_faces.FindIndex(face) - 1;
    for (const std::string& name : body.face_names(index)) {
      namer.add(face, name);
    }
  }
  for (const Kept& piece : kept_origins) {
    if (piece.origin < 0) {
      const NamedTool& tool = tools[static_cast<std::size_t>(piece.tool)];
      if (tool.names == nullptr) {
        namer.add(piece.face, tool.name);
        continue;
      }
      for (const std::string& name : tool.names->names_of_face(piece.source)) {
        namer.add(piece.face, name);
      }
      continue;
    }
    for (const std::string& name : body.face_names(piece.origin)) {
      namer.add(piece.face, name);
    }
  }
  if (extras != nullptr) {
    ShapeMap as_they_were;
    for (const Kept& piece : kept_origins) {
      extras->tool_pieces += piece.origin < 0 ? std::size_t{1} : std::size_t{0};
      if (!body_faces.Contains(piece.face)) {
        extras->changed.push_back(piece.face);
        extras->made.push_back({TopoDS::Face(piece.face), piece.origin});
      } else {
        as_they_were.Add(piece.face);
      }
    }
    for (const TopoDS_Shape& face : near_faces) {
      (as_they_were.Contains(face) ? extras->near_kept : extras->taken).push_back(body_faces.FindIndex(face) - 1);
    }
    if (extras->finish) {
      namer.finish();
    }
  }
  trace.mark("names");
  ++g_local;
  g_tool_groups_by_point += tool_points;
  return LocalResult{edge_names ? namer.shape() : namer.shape_with_face_names(), true};
}

} // namespace

Bnd_Box local_tool_box(const TopoDS_Shape& tool) {
  Bnd_Box box;
  BRepBndLib::Add(tool, box, false);
  box.Enlarge(1.0e-3 * std::max(1.0, std::sqrt(box.SquareExtent())));
  return box;
}

std::optional<LocalPieces> local_boolean_pieces(const Shape& body, const NamedTool& tool, LocalOperation operation) {
  LocalExtras extras;
  extras.any_size = true;
  std::optional<LocalResult> done = local(body, {tool}, operation, false, &extras);
  if (!done) {
    return std::nullopt;
  }
  return LocalPieces{done->shape, std::move(extras.made), std::move(extras.taken), std::move(extras.near_kept)};
}

LocalResult local_boolean(const Shape& body, const TopoDS_Shape& tool, LocalOperation operation,
                          const std::string& tool_name, bool edge_names) {
  if (std::optional<LocalResult> done = local(body, {NamedTool{tool, tool_name}}, operation, edge_names)) {
    return *done;
  }
  return ordinary(body, tool, operation, tool_name, edge_names);
}

ShapePtr local_boolean_all(const Shape& body, const std::vector<NamedTool>& tools, LocalOperation operation,
                           bool* merged, bool edge_names) {
  if (merged != nullptr) {
    *merged = false;
  }
  if (tools.empty()) {
    throw std::invalid_argument("no tools for the local boolean");
  }
  if (tools.size() > 1) {
    if (std::optional<LocalResult> done = local(body, tools, operation, edge_names)) {
      if (merged != nullptr) {
        *merged = true;
      }
      return done->shape;
    }
  }
  ShapePtr current;
  for (std::size_t k = 0; k < tools.size(); ++k) {
    // (Those before the last with their faces' names only: the next reads
    // no more.)
    const bool last = k + 1 == tools.size();
    current = local_boolean(current ? *current : body, tools[k].shape, operation, tools[k].name, edge_names && last)
                  .shape;
  }
  return current;
}

ShapePtr local_boolean_named(const Shape& body, const Shape& tool, LocalOperation operation, const char* what) {
  std::vector<NamedTool> tools;
  ShapeMap in_solids;
  for (const TopoDS_Shape& solid : sub_shapes(tool.occt(), TopAbs_SOLID)) {
    tools.push_back({solid, std::string(), &tool});
    TopExp::MapShapes(solid, TopAbs_FACE, in_solids);
  }
  ShapeMap tool_faces;
  TopExp::MapShapes(tool.occt(), TopAbs_FACE, tool_faces);
  if (tools.empty() || tool_faces.Extent() != in_solids.Extent()) {
    return nullptr;
  }
  LocalExtras extras;
  extras.finish = true;
  std::optional<LocalResult> done;
  // (Where the kernel fails here or the check does not take the result,
  // the ordinary boolean, with its own retries, makes it.)
  try {
    done = local(body, tools, operation, true, &extras);
  } catch (const Standard_Failure&) {
    return nullptr;
  }
  if (!done || extras.tool_pieces == 0) {
    return nullptr;
  }
  try {
    require_valid_near(done->shape->occt(), compound_of(extras.changed), what);
  } catch (const Cancelled&) {
    throw;
  } catch (const std::runtime_error&) {
    return nullptr;
  }
  // The body's other faces are as the checker found them.
  if (body.checked_valid().value_or(false)) {
    done->shape->set_checked_valid(true);
  }
  ++g_named;
  return done->shape;
}

int local_cut_faces() { return g_local_cut_faces.load(); }

int set_local_cut_faces(int faces) { return g_local_cut_faces.exchange(faces); }

LocalCounts local_counts() {
  LocalCounts counts;
  counts.local = g_local.load();
  counts.tool_groups_by_point = g_tool_groups_by_point.load();
  counts.named = g_named.load();
  counts.tool_faces_left_out = g_tool_faces_left_out.load();
  counts.kept_near_other = g_kept_near_other.load();
  counts.kept_crossing = g_kept_crossing.load();
  counts.kept_unproven = g_kept_unproven.load();
  counts.kept_unbounded = g_kept_unbounded.load();
  return counts;
}

bool leave_out_clear_faces() { return g_leave_out_clear.load(); }

bool set_leave_out_clear_faces(bool on) { return g_leave_out_clear.exchange(on); }

void require_valid_near(const TopoDS_Shape& result, const TopoDS_Shape& changed, const char* operation) {
  // The changed faces themselves.
  require_valid(changed, operation);
  require_closed_near(result, changed, operation);
}

void require_closed_near(const TopoDS_Shape& result, const TopoDS_Shape& changed, const char* operation) {
  // Every edge of the changed faces has one face on each side in the result.
  ShapeMap edges;
  TopExp::MapShapes(changed, TopAbs_EDGE, edges);
  std::vector<int> forward(static_cast<std::size_t>(edges.Extent()), 0);
  std::vector<int> reversed(static_cast<std::size_t>(edges.Extent()), 0);
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      const int index = edges.FindIndex(e.Current());
      if (index <= 0 || BRep_Tool::Degenerated(TopoDS::Edge(e.Current()))) {
        continue;
      }
      (e.Current().Orientation() == TopAbs_FORWARD ? forward : reversed)[static_cast<std::size_t>(index - 1)] += 1;
    }
  }
  for (std::size_t i = 0; i < forward.size(); ++i) {
    if (BRep_Tool::Degenerated(TopoDS::Edge(edges(static_cast<int>(i) + 1)))) {
      continue;
    }
    if (forward[i] != 1 || reversed[i] != 1) {
      throw std::runtime_error(std::string(operation) + " produced an invalid shape (an open or misoriented shell)");
    }
  }
}

} // namespace mitcad::geometry::detail
