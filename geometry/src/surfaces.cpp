// SPDX-License-Identifier: MIT
#include "mitcad/geometry/surfaces.hpp"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdarg>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <map>
#include <memory>
#include <numeric>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepGProp_Face.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_MakeFilling.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeUpgrade_ShapeDivideContinuity.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/query.hpp"

#include "crease_ends.hpp"
#include "face_select.hpp"
#include "free_loops.hpp"
#include "history.hpp"
#include "offset_checks.hpp"
#include "sheet_edges.hpp"
#include "spine.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// The offsets' tolerance, as the face operations use (faceops.cpp).
constexpr double kTolerance = 1.0e-6;
// The sewing tolerance of a stitch asked for 0.
constexpr double kSewing = 1.0e-6;
// How far a sketch curve's end may lie from the end of an edge of a
// patch's loop that it meets (mm, mitcad#1972), as the model's geometric
// tolerance.
constexpr double kCurveGap = 1.0e-2;
// The largest step between an open boundary's points, and the most points
// one edge gives.
constexpr double kBoundaryStep = 0.25;
constexpr int kMostBoundaryPoints = 4000;
// The most a patch's approximation may turn its plate's normal along a G1
// or G2 edge (radians, mitcad#4222), as Boundary Surface's fill
// (surface_fills.cpp): its plate is solved to 0.01 rad and kept tangent far
// closer.
constexpr double kPatchKeptTangency = 0.002;

// Sewing can rebuild a shared edge with a tolerance from sampled pcurve
// deviations. Measure the new seam against both output faces and carry a
// tolerance increase onto its vertices (mitcad#2257).
void update_sewn_edge_tolerances(const BRepBuilderAPI_Sewing& sewing, const TopoDS_Shape& sewn) {
  if (sewing.NbContigousEdges() == 0) {
    return;
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapesAndUniqueAncestors(sewn, TopAbs_EDGE, TopAbs_FACE, faces);
  BRep_Builder builder;
  for (int i = 1; i <= sewing.NbContigousEdges(); ++i) {
    const TopoDS_Edge& edge = sewing.ContigousEdge(i);
    if (!faces.Contains(edge) || BRep_Tool::Degenerated(edge) ||
        !BRep_Tool::SameParameter(edge) || !BRep_Tool::SameRange(edge)) {
      continue;
    }
    const double tolerance = BRep_Tool::Tolerance(edge);
    double gap = tolerance;
    for (const TopoDS_Shape& face : faces.FindFromKey(edge)) {
      const auto deviation = detail::curve_on_surface_gap(edge, TopoDS::Face(face));
      if (deviation) {
        gap = std::max(gap, *deviation);
      }
    }
    if (gap > tolerance) {
      builder.UpdateEdge(edge, gap + Precision::Confusion());
      BRepLib::UpdateTolerances(edge, false);
    }
  }
}

// The refusal of a stitch whose sewing joined no two of its bodies while
// one of them is closed (mitcad#4246): the text of the model's
// KernelError::STITCH_NOTHING_SEWN, which the application translates.
constexpr const char* kNothingSewn = "the bodies share no open edges to sew; to join solids use Combine";

// Whether the shape is closed: it has faces, and each of them lies in a
// closed shell (a solid's, or a closed surface), so it has no open edge the
// sewing could join to another body. Surface bodies with open edges are not
// closed: several of them that meet nowhere still make one body of their
// pieces, as a design may gather them before a later stitch sews them to
// other faces (mitcad#4246, the reported design).
bool is_closed(const TopoDS_Shape& shape) {
  if (!TopExp_Explorer(shape, TopAbs_FACE).More() || TopExp_Explorer(shape, TopAbs_FACE, TopAbs_SHELL).More()) {
    return false;
  }
  for (TopExp_Explorer shell(shape, TopAbs_SHELL); shell.More(); shell.Next()) {
    if (!BRep_Tool::IsClosed(shell.Current())) {
      return false;
    }
  }
  return true;
}

// Whether the sewing joined faces of two different inputs (copies of the
// `count` inputs, sewn into `sewn`): a shell of the sewn shape holds faces
// of two of them. A solid has no open edges, so solids that touch or
// overlap come out as shells of one input each. A face of the result whose
// input is not known counts as joined, so that only a certain case is
// refused.
bool joins_inputs(const BRepBuilderAPI_Sewing& sewing, const detail::InputCopy& copy, std::size_t count,
                  const TopoDS_Shape& sewn) {
  NCollection_IndexedDataMap<TopoDS_Shape, std::size_t, TopTools_ShapeMapHasher> input_of;
  for (std::size_t i = 0; i < count; ++i) {
    for (TopExp_Explorer it(copy.shape(i), TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Shape& face = it.Current();
      const TopoDS_Shape image = sewing.IsModifiedSubShape(face) ? sewing.ModifiedSubShape(face) : face;
      for (TopExp_Explorer part(image, TopAbs_FACE); part.More(); part.Next()) {
        if (!input_of.Contains(part.Current())) {
          input_of.Add(part.Current(), i);
        }
      }
    }
  }
  for (TopExp_Explorer shell(sewn, TopAbs_SHELL); shell.More(); shell.Next()) {
    std::optional<std::size_t> first;
    for (TopExp_Explorer it(shell.Current(), TopAbs_FACE); it.More(); it.Next()) {
      if (!input_of.Contains(it.Current())) {
        return true;
      }
      const std::size_t input = input_of.FindFromKey(it.Current());
      if (first && *first != input) {
        return true;
      }
      first = input;
    }
  }
  return false;
}

// A shell of one face.
TopoDS_Shell shell_of(const TopoDS_Face& face) {
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  builder.Add(shell, face);
  return shell;
}

// The free edges of a body (edges of one face, not a seam of it), grouped
// into connected loops in a deterministic geometric order. Edge indices
// of `body`.
std::vector<std::vector<int>> free_loops(const Shape& body) {
  const detail::EdgeFaces edge_faces(body);
  std::vector<int> free_edges;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = body.edge(e);
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const std::vector<int> faces = edge_faces.at(e);
    if (faces.size() == 1 && !BRep_Tool::IsClosed(edge, body.face(faces.front()))) {
      free_edges.push_back(e);
    }
  }
  // Edges that share a vertex are in one loop (a union of sets).
  std::vector<std::size_t> parent(free_edges.size());
  std::iota(parent.begin(), parent.end(), std::size_t{0});
  const auto root = [&parent](std::size_t i) {
    while (parent[i] != i) {
      parent[i] = parent[parent[i]];
      i = parent[i];
    }
    return i;
  };
  ShapeMap vertices;
  std::map<int, std::size_t> first_at; // vertex index -> first free edge there
  for (std::size_t i = 0; i < free_edges.size(); ++i) {
    TopoDS_Vertex a;
    TopoDS_Vertex b;
    TopExp::Vertices(body.edge(free_edges[i]), a, b);
    for (const TopoDS_Vertex& v : {a, b}) {
      if (v.IsNull()) {
        continue;
      }
      const int index = vertices.Add(v);
      const auto found = first_at.find(index);
      if (found == first_at.end()) {
        first_at.emplace(index, i);
      } else {
        parent[root(i)] = root(found->second);
      }
    }
  }
  std::map<std::size_t, std::vector<int>> groups;
  for (std::size_t i = 0; i < free_edges.size(); ++i) {
    groups[root(i)].push_back(free_edges[i]);
  }
  std::vector<std::pair<detail::ShapeKey, std::vector<int>>> keyed;
  for (auto& entry : groups) {
    BRep_Builder builder;
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    for (const int e : entry.second) {
      builder.Add(wire, body.edge(e));
    }
    keyed.emplace_back(detail::shape_key(wire), std::move(entry.second));
  }
  std::stable_sort(keyed.begin(), keyed.end(),
                   [](const auto& x, const auto& y) { return x.first < y.first; });
  std::vector<std::vector<int>> loops;
  for (auto& entry : keyed) {
    loops.push_back(std::move(entry.second));
  }
  return loops;
}

// Whether every vertex of the edges ends two of them.
bool closes(const std::vector<TopoDS_Edge>& edges) {
  ShapeMap vertices;
  std::map<int, int> ends;
  for (const TopoDS_Edge& edge : edges) {
    TopoDS_Vertex a;
    TopoDS_Vertex b;
    TopExp::Vertices(edge, a, b);
    if (a.IsNull() || b.IsNull()) {
      return false;
    }
    ++ends[vertices.Add(a)];
    ++ends[vertices.Add(b)];
  }
  return !ends.empty() &&
         std::all_of(ends.begin(), ends.end(), [](const auto& entry) { return entry.second == 2; });
}

// The same for edges of the body, by index.
bool closes(const Shape& body, const std::vector<int>& edges) {
  std::vector<TopoDS_Edge> found;
  found.reserve(edges.size());
  for (const int e : edges) {
    found.push_back(body.edge(e));
  }
  return closes(found);
}

// The primary names of the faces a loop of free edges bounds, sorted, each
// once; unnamed faces are left out.
NameList loop_faces(const Shape& body, const detail::EdgeFaces& edge_faces, const std::vector<int>& loop) {
  NameList faces;
  for (const int e : loop) {
    for (const int f : edge_faces.at(e)) {
      std::string name = detail::primary_name(body, f);
      if (!name.empty()) {
        faces.push_back(std::move(name));
      }
    }
  }
  std::sort(faces.begin(), faces.end());
  faces.erase(std::unique(faces.begin(), faces.end()), faces.end());
  return faces;
}

// Points along the edge, its ends included, at most kBoundaryStep apart
// by parameter steps.
void sample_edge(const TopoDS_Edge& edge, std::vector<gp_Pnt>& points) {
  const BRepAdaptor_Curve curve(edge);
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  const double length = GCPnts_AbscissaPoint::Length(curve);
  int steps = 1;
  if (std::isfinite(length) && length > 0.0) {
    steps = static_cast<int>(std::min(std::ceil(length / kBoundaryStep), static_cast<double>(kMostBoundaryPoints)));
  }
  steps = std::max(steps, 4);
  for (int k = 0; k <= steps; ++k) {
    points.push_back(curve.Value(first + (last - first) * k / steps));
  }
}

// The order of a patch's constraint along an edge (the loop's continuity
// and each edge's own). The filling hands its GeomAbs_Shape on as the
// plate's order, 0 (G0), 1 (G1) or 2 (G2) (BRepFill_CurveConstraint
// refuses anything over 2 with "The continuity is not G0 G1 or G2"), so G2
// is the enumerator of value 2, GeomAbs_C1, not GeomAbs_G2 (3): every
// patch with a G2 edge was refused so (mitcad#4172, as Boundary Surface's
// in mitcad#4146).
GeomAbs_Shape order_of(Continuity continuity) {
  switch (continuity) {
  case Continuity::G1:
    return GeomAbs_G1;
  case Continuity::G2:
    return GeomAbs_C1;
  case Continuity::G0:
    break;
  }
  return GeomAbs_C0;
}

// The edges of the loop a patch fills, as indices of `body`.
std::vector<int> loop_edges(const Shape& body, const PatchLoop& loop) {
  std::vector<int> edges;
  if (loop.opening >= 0) {
    const std::vector<std::vector<int>> loops = free_loops(body);
    if (static_cast<std::size_t>(loop.opening) >= loops.size()) {
      throw std::invalid_argument("the body has no opening " + std::to_string(loop.opening) + " (it has " +
                                  std::to_string(loops.size()) + ")");
    }
    edges = loops[static_cast<std::size_t>(loop.opening)];
  } else {
    for (const std::string& name : loop.edges) {
      const std::vector<int> found = body.find_edges(name);
      if (found.empty()) {
        throw std::invalid_argument(no_edge_error(name));
      }
      for (const int e : found) {
        if (std::find(edges.begin(), edges.end(), e) == edges.end()) {
          edges.push_back(e);
        }
      }
    }
    // Single free edges beside them (mitcad#1955), as the surface
    // features pick them.
    if (!loop.openings.empty()) {
      for (const int e : detail::sheet_edges(body, {}, loop.openings)) {
        if (std::find(edges.begin(), edges.end(), e) == edges.end()) {
          edges.push_back(e);
        }
      }
    }
  }
  if (edges.empty()) {
    throw std::invalid_argument("the patch has no edges to fill");
  }
  return edges;
}

// The sketch curves of a patch's loop (mitcad#1972) as edges joined to the
// loop: each end is the vertex it meets within kCurveGap, an end of the
// body's `edges` of `copy` or of a curve before it (that vertex's
// tolerance widened to the gap, on the working copy), else its own.
std::vector<TopoDS_Edge> curve_edges(const Shape& copy, const std::vector<int>& edges, const Path& curves) {
  std::vector<TopoDS_Vertex> known;
  for (const int e : edges) {
    TopoDS_Vertex a;
    TopoDS_Vertex b;
    TopExp::Vertices(copy.edge(e), a, b);
    for (const TopoDS_Vertex& v : {a, b}) {
      if (!v.IsNull()) {
        known.push_back(v);
      }
    }
  }
  BRep_Builder builder;
  const auto meet = [&known, &builder](const TopoDS_Vertex& own) {
    const gp_Pnt p = BRep_Tool::Pnt(own);
    TopoDS_Vertex best;
    double nearest = kCurveGap;
    for (const TopoDS_Vertex& v : known) {
      const double d = BRep_Tool::Pnt(v).Distance(p);
      if (d <= nearest) {
        nearest = d;
        best = v;
      }
    }
    if (best.IsNull()) {
      known.push_back(own);
      return TopoDS::Vertex(own.Oriented(TopAbs_FORWARD));
    }
    if (nearest + kTolerance > BRep_Tool::Tolerance(best)) {
      builder.UpdateVertex(best, nearest + kTolerance);
    }
    return TopoDS::Vertex(best.Oriented(TopAbs_FORWARD));
  };
  std::vector<TopoDS_Edge> result;
  for (const PathCurve& piece : curves) {
    const TopoDS_Edge own = detail::model_edge(piece.curve);
    TopoDS_Vertex a;
    TopoDS_Vertex b;
    TopExp::Vertices(own, a, b);
    if (a.IsNull() || b.IsNull() || a.IsSame(b)) {
      throw std::invalid_argument("a closed sketch curve is a loop by itself; it cannot be part of a patch's loop");
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(own, first, last);
    if (curve.IsNull()) {
      throw std::runtime_error("a sketch curve of the patch has no curve");
    }
    const TopoDS_Vertex from = meet(a);
    const TopoDS_Vertex to = meet(b);
    if (from.IsSame(to)) {
      throw std::invalid_argument("a sketch curve of the patch meets the loop at one point only");
    }
    BRepBuilderAPI_MakeEdge make(curve, from, to, first, last);
    if (!make.IsDone()) {
      throw std::invalid_argument("a sketch curve of the patch does not meet the loop's edges");
    }
    result.push_back(make.Edge());
  }
  return result;
}

// Whether two points of the face (by parameter) lie on the surface of
// `reference` within `tolerance`.
bool lies_on(const TopoDS_Face& face, const TopoDS_Face& reference, double tolerance) {
  double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  const BRepAdaptor_Surface surface(face, false);
  const occ::handle<Geom_Surface> target = BRep_Tool::Surface(reference);
  if (target.IsNull()) {
    return false;
  }
  for (const double s : {0.5, 0.3}) {
    const gp_Pnt p = surface.Value(u1 + (u2 - u1) * s, v1 + (v2 - v1) * (1 - s));
    GeomAPI_ProjectPointOnSurf projection(p, target);
    if (projection.NbPoints() == 0 || projection.LowerDistance() > tolerance) {
      return false;
    }
  }
  return true;
}

// A point of the face in the middle of its parameters and the face's
// normal there, the face's orientation applied; false where the surface
// has no normal.
bool middle_normal(const TopoDS_Face& face, gp_Pnt& point, gp_Vec& normal) {
  double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  BRepGProp_Face props(face);
  props.Normal((u1 + u2) / 2, (v1 + v2) / 2, point, normal);
  if (normal.Magnitude() < 1.0e-12) {
    return false;
  }
  normal.Normalize();
  return true;
}

// Whether the face lies `distance` from the surface of `reference` along
// its normal, over the face: the middle of `face` is that far from the
// surface and above the face `reference` itself.
bool lies_over(const TopoDS_Face& face, const TopoDS_Face& reference, double distance, double tolerance) {
  gp_Pnt p;
  gp_Vec n;
  if (!middle_normal(face, p, n)) {
    return false;
  }
  const occ::handle<Geom_Surface> target = BRep_Tool::Surface(reference);
  if (target.IsNull()) {
    return false;
  }
  GeomAPI_ProjectPointOnSurf projection(p, target);
  if (projection.NbPoints() == 0 || std::abs(projection.LowerDistance() - std::abs(distance)) > tolerance) {
    return false;
  }
  double u = 0, v = 0;
  projection.LowerDistanceParameters(u, v);
  const BRepClass_FaceClassifier inside(reference, gp_Pnt2d(u, v), tolerance);
  return inside.State() == TopAbs_IN || inside.State() == TopAbs_ON;
}

// Whether the point lies on the face (within `tolerance` of its surface,
// inside its boundary).
bool contains_point(const TopoDS_Face& face, const gp_Pnt& point, double tolerance) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return false;
  }
  GeomAPI_ProjectPointOnSurf projection(point, surface);
  if (projection.NbPoints() == 0 || projection.LowerDistance() > tolerance) {
    return false;
  }
  double u = 0, v = 0;
  projection.LowerDistanceParameters(u, v);
  const BRepClass_FaceClassifier inside(face, gp_Pnt2d(u, v), tolerance);
  return inside.State() == TopAbs_IN || inside.State() == TopAbs_ON;
}

// The faces of an operation's history from a shape of its input.
std::vector<TopoDS_Shape> faces_from(const NCollection_List<TopoDS_Shape>& shapes) {
  std::vector<TopoDS_Shape> faces;
  for (const TopoDS_Shape& s : shapes) {
    if (s.ShapeType() == TopAbs_FACE) {
      faces.push_back(s);
    }
  }
  return faces;
}

// The sheet as OCCT's offset takes it: its one face or shell as itself, a
// compound of several as it is.
TopoDS_Shape offset_input(const TopoDS_Shape& shape) {
  if (shape.ShapeType() != TopAbs_COMPOUND) {
    return shape;
  }
  TopoDS_Iterator it(shape);
  if (!it.More()) {
    return shape;
  }
  const TopoDS_Shape only = it.Value();
  it.Next();
  return it.More() ? shape : only;
}

// Whether `image`, an offset of `original`, lies `distance` along the
// normal of `original` (against it when negative): the point that far
// from the middle of `original` is on the surface of `image`. OCCT offsets
// along the surfaces' normals, which a face's orientation may reverse.
bool along_normal(const TopoDS_Face& original, const TopoDS_Shape& image, double distance,
                  double tolerance) {
  gp_Pnt p;
  gp_Vec n;
  if (!middle_normal(original, p, n)) {
    return true;
  }
  const occ::handle<Geom_Surface> target = BRep_Tool::Surface(TopoDS::Face(image));
  if (target.IsNull()) {
    return true;
  }
  GeomAPI_ProjectPointOnSurf projection(p.Translated(n * distance), target);
  return projection.NbPoints() > 0 && projection.LowerDistance() <= tolerance;
}

// The images of a face of the input in an offset's result: what the
// history says it generated or became, else the face itself when the
// result has it.
std::vector<TopoDS_Shape> images_of(const BRepTools_History& history, const TopoDS_Face& face,
                                    const detail::FaceNamer& namer) {
  std::vector<TopoDS_Shape> images = faces_from(history.Generated(face));
  for (const TopoDS_Shape& image : faces_from(history.Modified(face))) {
    images.push_back(image);
  }
  if (images.empty() && namer.contains(face)) {
    images.push_back(face);
  }
  return images;
}

// Refuses a wall (or half-way offset) `wall` from the sheet whose reach passes
// a face's center of curvature, naming the first such face (mitcad#8090);
// returns when every face is flatter than that. `behind` is how far the sheet
// lies behind the one that is thickened (the half-way sheet of a symmetric
// Thicken): the radius and the reach are said from the latter.
void refuse_curved_wall(const Shape& sheet, double wall, double behind = 0.0) {
  for (int i = 0; i < sheet.face_count(); ++i) {
    if (const std::optional<double> radius = detail::tight_radius(sheet.face(i), wall)) {
      detail::refuse_tight_face(sheet, i, std::max(0.0, *radius - behind), std::abs(wall) - behind, "thicken",
                                "thickness");
    }
  }
}

// Refuses a wall whose far sides `images` (a face of the sheet and an image of
// it) keep a place past the face's center of curvature: a sound solid can be
// built on such a mirrored face (mitcad#8090). `behind` as refuse_curved_wall's.
void refuse_folded_images(const Shape& sheet, const std::vector<std::pair<int, TopoDS_Shape>>& images, double wall,
                          double tolerance, double behind = 0.0) {
  for (const auto& [i, image] : images) {
    if (detail::keeps_folded(sheet.face(i), TopoDS::Face(image), wall, tolerance)) {
      const double radius = detail::tight_radius(sheet.face(i), wall).value_or(std::abs(wall));
      detail::refuse_tight_face(sheet, i, std::max(0.0, radius - behind), std::abs(wall) - behind, "thicken",
                                "thickness");
    }
  }
}

// The sheet's faces offset by `distance` along their normals (the faces'
// orientations applied): a sheet whose faces keep the names of the faces
// they come from, joined with `join` where they meet at an angle. Throws
// when OCCT cannot offset it, and for a distance past a face's center of
// curvature (mitcad#8090).
ShapePtr offset_sheet(const Shape& sheet, double distance, GeomAbs_JoinType join) {
  const double side_tolerance = 1.0e-3 + 1.0e-3 * std::abs(distance);
  // The side OCCT took is checked on the first face; the offset is made
  // the other way when it took the other.
  for (const double d : {distance, -distance}) {
    // OCCT's offset writes into its input.
    const ShapePtr copy = detail::working_copy(sheet);
    BRepOffset_MakeOffset maker;
    maker.Initialize(offset_input(copy->occt()), d, kTolerance, BRepOffset_Skin, false, false, join, false);
    detail::interruptible([&](const Message_ProgressRange& range) { maker.MakeOffsetShape(range); });
    // (An offset with faces left untrimmed tells the side the kernel took,
    // mitcad#6514; refused below when that is the side asked for.)
    if (!detail::offset_readable(maker)) {
      if (maker.Error() == BRepOffset_C0Geometry) {
        throw std::runtime_error(detail::creased_offset_error(
            sheet, {}, "thicken failed; the surface could not be offset by half the thickness", "thicken"));
      }
      refuse_curved_wall(sheet, distance);
      throw std::runtime_error("thicken failed; the surface could not be offset by half the thickness");
    }
    const TopoDS_Shape result = maker.Shape();
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(copy->occt());
    const BRepTools_History history(arguments, maker);
    detail::FaceNamer namer(result);
    bool checked = false;
    bool right_side = true;
    std::vector<std::pair<int, TopoDS_Shape>> images;
    for (int i = 0; i < copy->face_count(); ++i) {
      const TopoDS_Face& original = copy->face(i);
      for (const TopoDS_Shape& image : images_of(history, original, namer)) {
        if (!namer.contains(image)) {
          continue;
        }
        images.emplace_back(i, image);
        if (!checked) {
          checked = true;
          right_side = along_normal(original, image, distance, side_tolerance);
        }
        if (!copy->face_names(i).empty() && !namer.named(image)) {
          namer.add(image, copy->face_names(i), -1);
        }
      }
    }
    if (right_side) {
      refuse_folded_images(sheet, images, distance, side_tolerance);
      if (!maker.IsDone()) {
        break;
      }
      namer.finish();
      return namer.shape();
    }
  }
  refuse_curved_wall(sheet, distance);
  throw std::runtime_error("thicken failed; the surface could not be offset by half the thickness");
}

// The surface's inner knots of its full degree lowered by one where it is
// smooth across them all the same (mitcad#2584): a B-spline through
// stations with their tangents (a die formed transition's ruled patches,
// cubic with each inner knot three times) is continuous in its first
// derivative but C0 by its knots, which the kernel's offset refuses. Only
// knots it is smooth across within a rounding go; the surface and its
// parameters stay as they were.
void lower_smooth_knots(const occ::handle<Geom_BSplineSurface>& surface) {
  constexpr double kSmooth = 1.0e-9;
  for (int k = surface->NbUKnots() - 1; k >= 2; --k) {
    if (surface->UMultiplicity(k) >= surface->UDegree()) {
      surface->RemoveUKnot(k, surface->UDegree() - 1, kSmooth);
    }
  }
  for (int k = surface->NbVKnots() - 1; k >= 2; --k) {
    if (surface->VMultiplicity(k) >= surface->VDegree()) {
      surface->RemoveVKnot(k, surface->VDegree() - 1, kSmooth);
    }
  }
}

// A copy of `spline`, the surface (or the basis of the surface) of `face`,
// segmented to the face's range of parameters; null when that range is
// empty on it.
occ::handle<Geom_BSplineSurface> segment_on_face(const TopoDS_Face& face,
                                                 const occ::handle<Geom_BSplineSurface>& spline) {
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
  if (!spline->IsUPeriodic()) {
    u0 = std::max(u0, su0);
    u1 = std::min(u1, su1);
  }
  if (!spline->IsVPeriodic()) {
    v0 = std::max(v0, sv0);
    v1 = std::min(v1, sv1);
  }
  if (!(u0 < u1 && v0 < v1)) {
    return {};
  }
  const occ::handle<Geom_BSplineSurface> segment = occ::down_cast<Geom_BSplineSurface>(spline->Copy());
  segment->Segment(u0, u1, v0, v1);
  return segment;
}

// The surface of a face over the face's own range: a B-spline (or an
// offset of one) segmented there, with its knots it is smooth across
// lowered when `lower`; null when it is not one or the segment is no
// smoother than the whole.
occ::handle<Geom_Surface> own_range(const TopoDS_Face& face, bool lower) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (surface.IsNull() || surface->Continuity() != GeomAbs_C0) {
    return {};
  }
  const occ::handle<Geom_OffsetSurface> offset = occ::down_cast<Geom_OffsetSurface>(surface);
  const occ::handle<Geom_BSplineSurface> spline =
      occ::down_cast<Geom_BSplineSurface>(offset.IsNull() ? surface : offset->BasisSurface());
  if (spline.IsNull()) {
    return {};
  }
  const occ::handle<Geom_BSplineSurface> segment = segment_on_face(face, spline);
  if (segment.IsNull()) {
    return {};
  }
  if (lower) {
    lower_smooth_knots(segment);
  }
  occ::handle<Geom_Surface> result(segment);
  if (!offset.IsNull()) {
    result = new Geom_OffsetSurface(segment, offset->Offset());
  }
  return result->Continuity() == GeomAbs_C0 ? occ::handle<Geom_Surface>() : result;
}

// The sheet with each face whose surface is only C0 continuous as a whole
// but smoother over the face itself on that part of it (own_range), the
// edges and the face names kept; null when no face needs it. The kernel's
// offset refuses C0 surfaces. The faces of a loft through two smooth
// sections are pieces of one surface continuous in its first derivative
// only where they meet (mitcad#2141); their offset (the half wall of a
// symmetric thicken, mitcad#2143) is a C0 surface as a whole, smooth over
// each face.
ShapePtr with_surfaces(const Shape& sheet, const std::vector<occ::handle<Geom_Surface>>& ranges);

ShapePtr on_own_ranges(const Shape& sheet, bool lower = false) {
  std::vector<occ::handle<Geom_Surface>> ranges;
  bool any = false;
  for (int i = 0; i < sheet.face_count(); ++i) {
    ranges.push_back(own_range(sheet.face(i), lower));
    any = any || !ranges.back().IsNull();
  }
  if (!any) {
    return nullptr;
  }
  return with_surfaces(sheet, ranges);
}

// The sheet with the faces that have a surface in `ranges` (one per face,
// null for a face kept as it is) on that surface, which keeps the face's
// parameters: the edges, their curves on the faces and the face names
// kept.
ShapePtr with_surfaces(const Shape& sheet, const std::vector<occ::handle<Geom_Surface>>& ranges) {
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  std::vector<Shape::NamedFace> faces;
  for (int i = 0; i < sheet.face_count(); ++i) {
    const TopoDS_Face& face = sheet.face(i);
    if (ranges[static_cast<std::size_t>(i)].IsNull()) {
      builder.Add(shell, face);
      faces.push_back({face, sheet.face_names(i)});
      continue;
    }
    const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
    TopLoc_Location location;
    BRep_Tool::Surface(forward, location);
    TopoDS_Face fresh = TopoDS::Face(forward.EmptyCopied());
    builder.UpdateFace(fresh, ranges[static_cast<std::size_t>(i)], location, BRep_Tool::Tolerance(forward));
    // The edges' curves on the face, the same on the segment (it keeps the
    // surface's parameters).
    for (TopExp_Explorer e(forward, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      double first = 0.0;
      double last = 0.0;
      const double tolerance = BRep_Tool::Tolerance(edge);
      if (BRep_Tool::IsClosed(edge, forward)) {
        const TopoDS_Edge ahead = TopoDS::Edge(edge.Oriented(TopAbs_FORWARD));
        const TopoDS_Edge back = TopoDS::Edge(edge.Oriented(TopAbs_REVERSED));
        const occ::handle<Geom2d_Curve> c1 = BRep_Tool::CurveOnSurface(ahead, forward, first, last);
        const occ::handle<Geom2d_Curve> c2 = BRep_Tool::CurveOnSurface(back, forward, first, last);
        builder.UpdateEdge(ahead, c1, c2, fresh, tolerance);
      } else {
        builder.UpdateEdge(edge, BRep_Tool::CurveOnSurface(edge, forward, first, last), fresh, tolerance);
      }
      builder.Range(edge, fresh, first, last);
    }
    for (TopoDS_Iterator w(forward); w.More(); w.Next()) {
      builder.Add(fresh, w.Value());
    }
    fresh.Orientation(face.Orientation());
    builder.Add(shell, fresh);
    faces.push_back({fresh, sheet.face_names(i)});
  }
  return std::make_shared<Shape>(shell, faces);
}

// The inner knots of `surface` lowered, where it is continuous in its
// second derivative across them within `tolerance`, to the multiplicity
// that says so (the degree less two); how many were lowered.
int lower_knots_to_c2(const occ::handle<Geom_BSplineSurface>& surface, double tolerance) {
  int lowered = 0;
  const int u_target = surface->UDegree() - 2;
  if (u_target >= 0) {
    for (int k = surface->NbUKnots() - 1; k >= 2; --k) {
      if (surface->UMultiplicity(k) > u_target && surface->RemoveUKnot(k, u_target, tolerance)) {
        ++lowered;
      }
    }
  }
  const int v_target = surface->VDegree() - 2;
  if (v_target >= 0) {
    for (int k = surface->NbVKnots() - 1; k >= 2; --k) {
      if (surface->VMultiplicity(k) > v_target && surface->RemoveVKnot(k, v_target, tolerance)) {
        ++lowered;
      }
    }
  }
  return lowered;
}

// The surface of a face on an offset of a B-spline that is C0 continuous
// (the basis only C1 at some knots) with its basis, segmented to the face,
// lowered to C2 at the knots where it is so within Precision::Confusion()
// (lower_knots_to_c2); null when no knot was lowered. In the face's own
// frame (without its location).
occ::handle<Geom_Surface> offset_basis_lowered(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Geom_OffsetSurface> offset =
      occ::down_cast<Geom_OffsetSurface>(BRep_Tool::Surface(face, location));
  if (offset.IsNull() || offset->Continuity() != GeomAbs_C0) {
    return {};
  }
  const occ::handle<Geom_BSplineSurface> spline = occ::down_cast<Geom_BSplineSurface>(offset->BasisSurface());
  if (spline.IsNull()) {
    return {};
  }
  try {
    const occ::handle<Geom_BSplineSurface> segment = segment_on_face(face, spline);
    if (segment.IsNull() || lower_knots_to_c2(segment, Precision::Confusion()) == 0) {
      return {};
    }
    return new Geom_OffsetSurface(segment, offset->Offset());
  } catch (const Standard_Failure&) {
    return {};
  }
}

// The sheet with each face on an offset of a B-spline whose basis is only
// C1 at knots where it is C2 within Precision::Confusion() on that basis
// with those knots lowered (offset_basis_lowered), the edges, their curves
// on the faces and the face names kept; null when no face has one. OCCT's
// split at the creases (split_at_creases) removes such knots from a copy
// of an offset's basis instead of cutting the face there, but leaves the
// face's offset on the basis it had, still C0, which the kernel's offset
// refuses (BRepOffset_C0Geometry): the half-way sheet of a symmetric
// thicken of a surface loft with four rails, whose faces are degree 9
// across with a knot of multiplicity 8, failed so at once (mitcad#5672).
// The tolerance is the split's own, so a knot lowered here is one the split
// would not cut at, and one it would cut at stays for it.
ShapePtr offset_bases_lowered(const Shape& sheet) {
  std::vector<occ::handle<Geom_Surface>> surfaces;
  bool any = false;
  for (int i = 0; i < sheet.face_count(); ++i) {
    surfaces.push_back(offset_basis_lowered(sheet.face(i)));
    any = any || !surfaces.back().IsNull();
  }
  return any ? with_surfaces(sheet, surfaces) : nullptr;
}

// The sheet with each face whose surface is still only C0 continuous over
// the face itself split at its creases into C1 pieces that keep the face's
// names; null when no face has one. One face can be smooth (tangent-
// continuous) and continuous only in its first derivative along lines
// inside it, its offset then only C0 there, which the kernel's offset
// refuses: the side of a loft through sections merged into one smooth edge
// each, along its sections' former joins (a slot's lines and arcs,
// mitcad#2271), offset by half a symmetric thicken. Each piece offsets on
// its own, which gives the same wall (as the shell's split_at_creases).
ShapePtr split_at_creases(const Shape& sheet) {
  bool creased = false;
  for (int i = 0; i < sheet.face_count() && !creased; ++i) {
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(sheet.face(i));
    creased = !surface.IsNull() && surface->Continuity() == GeomAbs_C0;
  }
  if (!creased) {
    return nullptr;
  }
  ShapeUpgrade_ShapeDivideContinuity divide(sheet.occt());
  divide.SetSurfaceCriterion(GeomAbs_C1);
  if (!divide.Perform()) {
    return nullptr;
  }
  const TopoDS_Shape split = divide.Result();
  if (split.IsNull()) {
    return nullptr;
  }
  const occ::handle<ShapeBuild_ReShape> context = divide.GetContext();
  std::vector<Shape::NamedFace> faces;
  for (int i = 0; i < sheet.face_count(); ++i) {
    for (TopExp_Explorer it(context->Apply(sheet.face(i)), TopAbs_FACE); it.More(); it.Next()) {
      faces.push_back({it.Current(), sheet.face_names(i)});
    }
  }
  return std::make_shared<Shape>(split, faces);
}

// OCCT's thick offset of the sheet by `d` with the join `join`; the sheet
// is written into.
std::unique_ptr<BRepOffset_MakeOffset> offset_of(const Shape& sheet, double d, GeomAbs_JoinType join) {
  auto maker = std::make_unique<BRepOffset_MakeOffset>();
  maker->Initialize(offset_input(sheet.occt()), d, kTolerance, BRepOffset_Skin, false, false, join, true);
  detail::interruptible([&](const Message_ProgressRange& range) { maker->MakeOffsetShape(range); });
  return maker;
}

// --- Thicken's trace (mitcad#5672)

// Whether MITCAD_TRACE_THICKEN is set (not empty): Thicken then says on the
// standard error which sheet it offsets (each face's surface, how its faces
// meet along the edges they share) and when each of its steps starts and
// how long it took (lines `thicken: …`), so that a step that does not
// return (a surface loft with four rails ran into the kernel's time limit,
// mitcad#5672) is found by the last line it wrote; nothing else changes.
bool tracing_thicken() {
#ifdef _WIN32
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_TRACE_THICKEN") != 0 || value == nullptr) {
    return false;
  }
  const bool on = value[0] != '\0';
  std::free(value);
  return on;
#else
  const char* value = std::getenv("MITCAD_TRACE_THICKEN");
  return value != nullptr && value[0] != '\0';
#endif
}

// One line of the trace, written out at once.
#if defined(__GNUC__) || defined(__clang__)
__attribute__((format(printf, 1, 2)))
#endif
void thicken_line(const char* format, ...) {
  char line[768];
  va_list args;
  va_start(args, format);
  std::vsnprintf(line, sizeof line, format, args);
  va_end(args);
  std::fprintf(stderr, "thicken: %s\n", line);
  std::fflush(stderr);
}

// A step of the trace: a line as it starts and one as it ends, with how
// long it took and whether it ended by an exception.
class ThickenStep {
public:
  explicit ThickenStep(std::string what)
      : m_what(std::move(what)), m_on(tracing_thicken()), m_uncaught(std::uncaught_exceptions()),
        m_start(std::chrono::steady_clock::now()) {
    if (m_on) {
      thicken_line("%s: starts", m_what.c_str());
    }
  }
  ThickenStep(const ThickenStep&) = delete;
  ThickenStep& operator=(const ThickenStep&) = delete;
  ~ThickenStep() {
    if (m_on) {
      const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - m_start).count();
      thicken_line("%s: %s after %.3f s", m_what.c_str(),
                   std::uncaught_exceptions() > m_uncaught ? "failed" : "done", seconds);
    }
  }

private:
  std::string m_what;
  bool m_on;
  int m_uncaught;
  std::chrono::steady_clock::time_point m_start;
};

const char* continuity_words(GeomAbs_Shape continuity) {
  switch (continuity) {
  case GeomAbs_C0:
    return "C0";
  case GeomAbs_G1:
    return "G1";
  case GeomAbs_C1:
    return "C1";
  case GeomAbs_G2:
    return "G2";
  case GeomAbs_C2:
    return "C2";
  case GeomAbs_C3:
    return "C3";
  case GeomAbs_CN:
    return "CN";
  }
  return "?";
}

// A face's surface for the trace: its kind, a B-spline's degrees, poles,
// knots and continuity, and the face's range of parameters on it.
std::string surface_words(const TopoDS_Face& face) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return "no surface";
  }
  char text[512];
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const occ::handle<Geom_OffsetSurface> offset = occ::down_cast<Geom_OffsetSurface>(surface);
  const occ::handle<Geom_Surface> basis = offset.IsNull() ? surface : offset->BasisSurface();
  const occ::handle<Geom_BSplineSurface> spline = occ::down_cast<Geom_BSplineSurface>(basis);
  if (spline.IsNull()) {
    std::snprintf(text, sizeof text, "%s%s, %s, on u %.6g..%.6g, v %.6g..%.6g",
                  offset.IsNull() ? "" : "offset of ", basis->DynamicType()->Name(),
                  continuity_words(surface->Continuity()), u0, u1, v0, v1);
    return text;
  }
  std::snprintf(text, sizeof text,
                "%sB-spline of degrees %d x %d, %d x %d poles, %d x %d knots%s%s%s, %s, on u %.6g..%.6g "
                "(of %.6g..%.6g), v %.6g..%.6g (of %.6g..%.6g)",
                offset.IsNull() ? "" : "offset of a ", spline->UDegree(), spline->VDegree(), spline->NbUPoles(),
                spline->NbVPoles(), spline->NbUKnots(), spline->NbVKnots(),
                spline->IsURational() || spline->IsVRational() ? ", rational" : "",
                spline->IsUPeriodic() ? ", periodic in u" : "", spline->IsVPeriodic() ? ", periodic in v" : "",
                continuity_words(surface->Continuity()), u0, u1, spline->UKnot(1), spline->UKnot(spline->NbUKnots()),
                v0, v1, spline->VKnot(1), spline->VKnot(spline->NbVKnots()));
  return text;
}

// How the two faces of an edge meet, at seventeen points along it.
struct EdgeKink {
  bool measured = false;
  double largest = 0.0;  // the largest angle between their normals (radians, orientations applied)
  double smallest = 0.0; // the smallest one
  double gap = 0.0;      // the largest distance between the edge's curves on them (mm)
  double at_start = 0.0; // the angle at the edge's start (radians)
  double at_end = 0.0;   // the angle at its end
  // Where the angle is largest: whether the second face folds away from
  // the first one's normal there (a ridge on the normals' side, a valley
  // on the other).
  bool ridge = false;
};

// A unit direction from `uv` on face `face`'s surface into the face: toward
// the middle of its range of parameters (the faces Thicken traces are
// bands whose middle lies inside them).
gp_Vec into_face(const TopoDS_Face& face, const occ::handle<Geom_Surface>& surface, const gp_Pnt2d& uv) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const gp_Vec2d toward(uv, gp_Pnt2d((u0 + u1) / 2, (v0 + v1) / 2));
  if (toward.Magnitude() <= 1.0e-12) {
    return gp_Vec(0, 0, 0);
  }
  const gp_Vec2d step = toward.Normalized() * (1.0e-4 * std::max(u1 - u0, v1 - v0));
  const gp_Vec into(surface->Value(uv.X(), uv.Y()),
                    surface->Value(uv.X() + step.X(), uv.Y() + step.Y()));
  return into.Magnitude() > 1.0e-15 ? into.Normalized() : gp_Vec(0, 0, 0);
}

EdgeKink edge_kink(const TopoDS_Edge& edge, const TopoDS_Face& a, const TopoDS_Face& b) {
  EdgeKink kink;
  double fa = 0.0;
  double la = 0.0;
  double fb = 0.0;
  double lb = 0.0;
  const occ::handle<Geom2d_Curve> ca = BRep_Tool::CurveOnSurface(edge, a, fa, la);
  const occ::handle<Geom2d_Curve> cb = BRep_Tool::CurveOnSurface(edge, b, fb, lb);
  const occ::handle<Geom_Surface> sa = BRep_Tool::Surface(a);
  const occ::handle<Geom_Surface> sb = BRep_Tool::Surface(b);
  if (ca.IsNull() || cb.IsNull() || sa.IsNull() || sb.IsNull()) {
    return kink;
  }
  kink.measured = true;
  kink.smallest = 3.14159265358979323846;
  for (int k = 0; k <= 16; ++k) {
    const double t = k / 16.0;
    const gp_Pnt2d uva = ca->Value(fa + (la - fa) * t);
    const gp_Pnt2d uvb = cb->Value(fb + (lb - fb) * t);
    gp_Pnt pa;
    gp_Pnt pb;
    gp_Vec dua;
    gp_Vec dva;
    gp_Vec dub;
    gp_Vec dvb;
    sa->D1(uva.X(), uva.Y(), pa, dua, dva);
    sb->D1(uvb.X(), uvb.Y(), pb, dub, dvb);
    gp_Vec na = dua.Crossed(dva);
    gp_Vec nb = dub.Crossed(dvb);
    if (a.Orientation() == TopAbs_REVERSED) {
      na.Reverse();
    }
    if (b.Orientation() == TopAbs_REVERSED) {
      nb.Reverse();
    }
    kink.gap = std::max(kink.gap, pa.Distance(pb));
    if (na.Magnitude() <= 1.0e-12 || nb.Magnitude() <= 1.0e-12) {
      continue;
    }
    const double angle = na.Angle(nb);
    if (k == 0) {
      kink.at_start = angle;
    } else if (k == 16) {
      kink.at_end = angle;
    }
    kink.smallest = std::min(kink.smallest, angle);
    if (angle >= kink.largest) {
      kink.largest = angle;
      kink.ridge = na.Dot(into_face(b, sb, uvb)) < 0.0;
    }
  }
  return kink;
}

// The sheet Thicken offsets, for the trace (`what` says which): its faces'
// surfaces and, for each edge two faces share, how they meet there.
void trace_sheet(const Shape& sheet, const char* what) {
  if (!tracing_thicken()) {
    return;
  }
  thicken_line("%s: %d faces, %d edges", what, sheet.face_count(), sheet.edge_count());
  for (int i = 0; i < sheet.face_count(); ++i) {
    thicken_line("%s: face %d (%s, %s): %s", what, i, detail::primary_name(sheet, i).c_str(),
                 sheet.face(i).Orientation() == TopAbs_REVERSED ? "reversed" : "forward",
                 surface_words(sheet.face(i)).c_str());
  }
  const detail::EdgeFaces edge_faces(sheet);
  int free_edges = 0;
  for (int e = 0; e < sheet.edge_count(); ++e) {
    const std::vector<int> faces = edge_faces.at(e);
    const TopoDS_Edge& edge = sheet.edge(e);
    if (faces.size() != 2) {
      free_edges += faces.size() == 1 && !BRep_Tool::Degenerated(edge) ? 1 : 0;
      continue;
    }
    const EdgeKink kink = edge_kink(edge, sheet.face(faces.front()), sheet.face(faces.back()));
    if (!kink.measured) {
      thicken_line("%s: edge %d between faces %d and %d: not measured (a face has no curve of it)", what, e,
                   faces.front(), faces.back());
      continue;
    }
    constexpr double kDegrees = 180.0 / 3.14159265358979323846;
    thicken_line("%s: edge %d between faces %d and %d: normals %.6g to %.6g degrees apart (at the most a %s on "
                 "the normals' side), its curves on them up to %.3g mm apart, tolerance %.3g mm",
                 what, e, faces.front(), faces.back(), kink.smallest * kDegrees, kink.largest * kDegrees,
                 kink.ridge ? "ridge" : "valley", kink.gap, BRep_Tool::Tolerance(edge));
  }
  thicken_line("%s: %d free edges", what, free_edges);
}

// --- Creases that run out into tangencies at both ends (mitcad#5672)

// Faces whose normals at the ends of their edge are this close (radians)
// meet tangentially there.
constexpr double kTangentEnd = 1.0 * 3.14159265358979323846 / 180.0;
// Faces whose normals along their edge are this far apart somewhere
// (radians) meet at a crease there: what the kernel's offset no longer
// takes for tangent faces (ChFi3d::IsTangentFaces compares the normals
// within a tenth of a radian) and joins as a sharp edge.
constexpr double kCrease = 0.1;

// Whether two faces of the sheet meet along an edge at a crease that runs
// out into a tangency at both of its ends: tangent where the edge starts
// and ends, creased between. A surface loft through smooth closed sections
// with four rails is made so (its faces are tangent at the sections and
// bent towards their rails each on its own between them, mitcad#5697): the
// offsets of two such faces touch where the faces are tangent, and the
// kernel's intersection join, which intersects them along the whole edge,
// ran for minutes there and into the kernel's time limit (mitcad#5672).
// A crease that is sharp at one end and tangent at the other (a die formed
// transition's bands, mitcad#2584) is not one.
bool creases_tangent_at_ends(const Shape& sheet) {
  const detail::EdgeFaces edge_faces(sheet);
  for (int e = 0; e < sheet.edge_count(); ++e) {
    const TopoDS_Edge& edge = sheet.edge(e);
    const std::vector<int> faces = edge_faces.at(e);
    if (faces.size() != 2 || faces.front() == faces.back() || BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const EdgeKink kink = edge_kink(edge, sheet.face(faces.front()), sheet.face(faces.back()));
    if (kink.measured && kink.largest >= kCrease && kink.at_start < kTangentEnd && kink.at_end < kTangentEnd) {
      if (tracing_thicken()) {
        thicken_line("edge %d between faces %d and %d: a crease that runs out into tangencies at both ends", e,
                     faces.front(), faces.back());
      }
      return true;
    }
  }
  return false;
}

// What Thicken says where the arc join leaves no sound solid over such
// creases (the intersection join is not tried there).
const char* const kCreaseRefusal =
    "thicken failed; faces of the surface meet at creases that run out into tangencies at both ends, and the "
    "wall could not be joined over them";

// offset_of() as a step of the trace, with what the kernel's offset gave.
std::unique_ptr<BRepOffset_MakeOffset> traced_offset(const Shape& sheet, double d, GeomAbs_JoinType join) {
  const char* how = join == GeomAbs_Intersection ? "intersection" : "arc";
  char what[128];
  std::snprintf(what, sizeof what, "the thick offset by %.6g mm with the %s join", d, how);
  std::unique_ptr<BRepOffset_MakeOffset> maker;
  {
    const ThickenStep step(what);
    maker = offset_of(sheet, d, join);
  }
  if (tracing_thicken()) {
    int solids = 0;
    int faces = 0;
    if (maker->IsDone()) {
      for (TopExp_Explorer it(maker->Shape(), TopAbs_SOLID); it.More(); it.Next()) {
        ++solids;
      }
      for (TopExp_Explorer it(maker->Shape(), TopAbs_FACE); it.More(); it.Next()) {
        ++faces;
      }
    }
    thicken_line("%s: %s, error %d, %d solids, %d faces", what, maker->IsDone() ? "done" : "not done",
                 static_cast<int>(maker->Error()), solids, faces);
  }
  return maker;
}

// Whether the kernel's offset gave a solid the checker finds sound (`what`
// names it for the trace). One with faces left untrimmed can be sound too
// (mitcad#6514); thick_solid refuses it once it knows its side.
bool sound_solid(const BRepOffset_MakeOffset& maker, const char* what) {
  if (!detail::offset_readable(maker) || !TopExp_Explorer(maker.Shape(), TopAbs_SOLID).More()) {
    return false;
  }
  const ThickenStep step(std::string("the check of ") + what);
  const bool sound = BRepCheck_Analyzer(maker.Shape()).IsValid();
  if (tracing_thicken()) {
    thicken_line("the check of %s: %s", what, sound ? "sound" : "not sound");
  }
  return sound;
}

// --- Thicken's checks of OCCT's wall (mitcad#5488), as Offset Surface's
// (mitcad#5408)

// Refuses a wall `wall` thick that closes face `index` of the sheet:
// nothing of the face's far side is left (a strip between two walls the
// thickness brings together, as the 2 mm bottom of a U thickened 1 mm or
// more toward its inside). The width is said where it can be measured (a
// planar face). A face the wall passes the center of curvature of is closed by
// its own bend, not by its neighbours, and refused for that (mitcad#8090;
// `behind` as refuse_curved_wall's).
[[noreturn]] void refuse_closed_wall(const Shape& sheet, int index, double wall, double behind) {
  if (const std::optional<double> radius = detail::tight_radius(sheet.face(index), wall)) {
    detail::refuse_tight_face(sheet, index, std::max(0.0, *radius - behind), std::abs(wall) - behind, "thicken",
                              "thickness");
  }
  const std::string face = detail::primary_name(sheet, index);
  const double width = detail::planar_face_width(sheet.face(index));
  const std::string wide = width > 0.0 ? detail::offset_length_text(width) + " wide" : std::string();
  const std::string said = std::string("thicken: the thickness closes a face") +
                           (width > 0.0 ? " " + wide : std::string()) +
                           ": the walls on either side of it meet or cross over it";
  const std::string why =
      (width > 0.0 ? ": it is " + wide + ", and its neighbors' walls meet across it" : std::string()) +
      " (its far side has no face in the thickened solid)";
  std::vector<ErrorPlace> places;
  if (!face.empty()) {
    places.push_back(face_place(face));
  }
  throw std::runtime_error(placed_error(said,
                                        "thicken: the thickness " + detail::offset_length_text(std::abs(wall)) +
                                            " closes " + (face.empty() ? std::string("a face") : "face " + face) +
                                            why,
                                        places));
}

// The face of the sheet a wall `wall` thick closes: one that the kernel's
// offset of the sheet's faces alone by `wall` (no walls, as Offset Surface
// makes it) leaves without an image, on the side asked for; -1 when every
// face keeps one or the offset fails. Asked only where the thick offset
// failed or gave a solid that is not sound, to say why.
int closing_face(const Shape& sheet, double wall) {
  const double side_tolerance = 1.0e-3 + 1.0e-3 * std::abs(wall);
  for (const double d : {wall, -wall}) {
    try {
      // OCCT's offset writes into its input.
      const ShapePtr copy = detail::working_copy(sheet);
      BRepOffset_MakeOffset maker;
      maker.Initialize(offset_input(copy->occt()), d, kTolerance, BRepOffset_Skin, false, false,
                       GeomAbs_Intersection, false);
      detail::interruptible([&](const Message_ProgressRange& range) { maker.MakeOffsetShape(range); });
      // (Where a face closes, its neighbours are left untrimmed and the
      // offset is not done, mitcad#6514: its history tells the face.)
      if (!detail::offset_readable(maker)) {
        continue;
      }
      NCollection_List<TopoDS_Shape> arguments;
      arguments.Append(copy->occt());
      const BRepTools_History history(arguments, maker);
      const detail::FaceNamer namer(maker.Shape());
      bool checked = false;
      bool right_side = true;
      int closed = -1;
      for (int i = 0; i < copy->face_count(); ++i) {
        bool imaged = false;
        for (const TopoDS_Shape& image : images_of(history, copy->face(i), namer)) {
          if (!namer.contains(image)) {
            continue;
          }
          imaged = true;
          if (!checked) {
            checked = true;
            right_side = along_normal(copy->face(i), image, wall, side_tolerance);
          }
        }
        if (!imaged && closed < 0) {
          closed = i;
        }
      }
      if (checked && right_side) {
        return closed;
      }
    } catch (const Standard_Failure&) {
      // The kernel's offset failed this way: it tells nothing.
    }
  }
  return -1;
}

// Refuses a thick offset that failed (`why`): naming the face the
// thickness closes where it closes one (mitcad#5488) or whose center of
// curvature it passes (mitcad#8090, `behind` as refuse_curved_wall's), else
// with `why`.
// Without `search` (a sheet with creases that run out into tangencies at
// both ends, whose intersection-join offset closing_face() makes ran into
// the kernel's time limit, mitcad#5672) only with `why`.
[[noreturn]] void refuse_wall(const Shape& sheet, double wall, const std::string& why, bool search, double behind) {
  if (!search) {
    throw std::runtime_error(why);
  }
  // (mitcad#7098) Said where the search is given up at the time limit.
  const detail::FailureSoFar so_far(why);
  const int closed = closing_face(sheet, wall);
  if (closed >= 0) {
    refuse_closed_wall(sheet, closed, wall, behind);
  }
  refuse_curved_wall(sheet, wall, behind);
  throw std::runtime_error(why);
}

// Whether a face of `result` lies `wall` over face `original` of the
// sheet (its far side).
bool has_face_over(const TopoDS_Shape& result, const TopoDS_Face& original, double wall, double tolerance) {
  for (TopExp_Explorer it(result, TopAbs_FACE); it.More(); it.Next()) {
    if (lies_over(TopoDS::Face(it.Current()), original, wall, tolerance)) {
      return true;
    }
  }
  return false;
}

// What a Thicken knows of the walls where the sheet's free edges cross its
// sharp creases (mitcad#8161, crease_ends.hpp).
struct CreaseWalls {
  detail::WallSurfaces surfaces; // of the walls on both sides of the sheet
  bool exact = false;            // whether the last wall made has its ends there made exactly
  ShapePtr sheet;                // the copy of the sheet that wall stands on
  ShapePtr solid;                // and the wall
};

// The name without the number of a piece.
std::string unnumbered(std::string name) {
  const std::size_t mark = name.find_last_not_of("0123456789");
  if (mark != std::string::npos && mark + 1 < name.size() && name[mark] == '#') {
    name.resize(mark);
  }
  return name;
}

NameList unnumbered(const NameList& names) {
  NameList bare;
  for (const std::string& name : names) {
    bare.push_back(unnumbered(name));
  }
  return bare;
}

// The kernel's thickened solid `thick` of the sheet, joined by intersection,
// with its walls' ends at the sheet's creases made exactly; `thick` itself
// where no free edge crosses a crease at an angle.
ShapePtr with_exact_ends(const std::string& feature, const Shape& sheet, const ShapePtr& thick, double wall,
                         CreaseWalls& walls) {
  const std::vector<detail::CreaseCrossing> crossings = detail::crease_crossings(sheet.occt());
  if (!detail::crosses_obliquely(crossings)) {
    return thick;
  }
  const ThickenStep step("the walls' ends across the sheet's creases");
  std::string why;
  const std::optional<detail::CreaseEnds> ends =
      detail::with_crease_ends(sheet.occt(), thick->occt(), wall, crossings, walls.surfaces, why);
  if (!ends) {
    if (tracing_thicken()) {
      thicken_line("the walls' ends stay the kernel's: %s", why.c_str());
    }
    return thick;
  }
  walls.exact = true;
  if (ends->replaced.empty()) {
    return thick;
  }
  detail::FaceNamer namer(ends->solid);
  const auto carry = [&](const TopoDS_Face& from, const TopoDS_Face& to) {
    if (namer.contains(to)) {
      namer.add(to, unnumbered(thick->names_of_face(from)), -1);
    }
  };
  for (int i = 0; i < thick->face_count(); ++i) {
    carry(thick->face(i), thick->face(i));
  }
  for (const auto& [old, fresh] : ends->replaced) {
    carry(old, fresh);
  }
  for (const TopoDS_Face& end : ends->added) {
    namer.add(end, face_name(feature, "wall"));
  }
  namer.finish();
  return namer.shape();
}

// The wall over a sheet of flat faces with a corner of its boundary where
// several creases end, made face by face and named as thicken() says; null for
// any other sheet and where the corners cannot be made exactly (the kernel's
// offset then has its try).
ShapePtr flat_solid(const std::string& feature, const Shape& sheet, double wall, CreaseWalls& walls) {
  if (!detail::ends_creases_at_a_corner(sheet.occt())) {
    return nullptr;
  }
  const ThickenStep step("the wall over flat faces, face by face");
  const ShapePtr copy = detail::working_copy(sheet);
  std::string why;
  const std::optional<detail::FlatWall> made = detail::flat_wall(copy->occt(), wall, walls.surfaces, why);
  if (!made) {
    if (tracing_thicken()) {
      thicken_line("the wall is left to the kernel's offset: %s", why.c_str());
    }
    return nullptr;
  }
  detail::FaceNamer namer(made->solid);
  const auto name = [&](const TopoDS_Face& face, const char* role, const TopoDS_Face& of) {
    const std::string from = detail::primary_name(*copy, copy->face_index(of));
    namer.add(face, from.empty() ? face_name(feature, "wall") : face_name(feature, role, from));
  };
  for (const auto& [face, offset] : made->offsets) {
    name(face, wall > 0 ? "back" : "front", face);
    name(offset, wall > 0 ? "front" : "back", face);
  }
  for (const auto& [face, on_edge] : made->walls) {
    name(on_edge, "wall", face);
  }
  for (const TopoDS_Face& end : made->ends) {
    namer.add(end, face_name(feature, "wall"));
  }
  namer.finish();
  walls.exact = true;
  walls.sheet = copy;
  return namer.shape();
}

// The solid between the sheet and its offset by `wall` along the faces'
// normals (against them when negative), named as thicken() says. `behind` is
// how far the sheet lies behind the one that is thickened (a symmetric
// Thicken's half-way sheet), for what a refusal says of a face's curvature.
// `walls` is what both sides of one sheet share, and hears whether the ends of
// the walls at the sheet's creases are exact.
ShapePtr thick_solid(const std::string& feature, const Shape& sheet, double wall, double behind = 0.0,
                     CreaseWalls* walls = nullptr) {
  const double tolerance = std::min(1.0e-4, std::abs(wall) / 4);
  const double side_tolerance = 1.0e-3 + 1.0e-3 * std::abs(wall);
  const std::string near_role = wall > 0 ? "back" : "front";
  const std::string far_role = wall > 0 ? "front" : "back";
  // Faces meeting at creases that run out into tangencies at both ends (a
  // surface loft with four rails, mitcad#5672): the arc join at once,
  // rounding each crease on its outside, and neither the intersection join
  // nor closing_face()'s offset, which ran into the kernel's time limit
  // over them; where the arc join gives no sound solid, refused in words.
  bool creased = false;
  {
    const ThickenStep step("the search for creases that run out into tangencies");
    creased = creases_tangent_at_ends(sheet);
  }
  const bool search = !creased;
  CreaseWalls own_walls;
  // Several creases that end at one corner of the sheet's outline: the kernel's
  // offset gives no sound solid there (W-676).
  if (!creased) {
    if (const ShapePtr flat = flat_solid(feature, sheet, wall, walls != nullptr ? *walls : own_walls)) {
      return flat;
    }
  }
  // The side OCCT took is checked on the first far face found; the wall
  // is made the other way when it took the other.
  for (const double d : {wall, -wall}) {
    // OCCT's offset writes into its input.
    ShapePtr copy = detail::working_copy(sheet);
    std::unique_ptr<BRepOffset_MakeOffset> maker =
        traced_offset(*copy, d, creased ? GeomAbs_Arc : GeomAbs_Intersection);
    bool by_arcs = creased;
    // (An offset with faces left untrimmed, not done, still tells the side
    // the kernel took: made the other way when that is the wrong one, else
    // refused below, mitcad#6514.)
    if (!detail::offset_readable(*maker)) {
      // A C0 face is refused before any offset (mitcad#5969): its crease
      // is the cause, not its curvature or the thickness.
      if (maker->Error() == BRepOffset_C0Geometry) {
        throw std::runtime_error(detail::creased_offset_error(
            sheet, {}, "thicken failed; the surface could not be thickened", "thicken"));
      }
      refuse_wall(sheet, wall,
                  creased ? std::string(kCreaseRefusal)
                          : std::string("thicken failed; the surface could not be thickened (a face may be "
                                        "more tightly curved than the thickness, or the faces meet at an "
                                        "inside corner the wall crosses)"),
                  search, behind);
    }
    if (creased && !sound_solid(*maker, "the arc join's solid")) {
      refuse_wall(sheet, wall, kCreaseRefusal, search, behind);
    }
    // Faces meeting at a crease that fades into a tangency along their
    // edge (a die formed transition's bands, sharp at a rectangle's corner
    // and smooth at the circle, mitcad#2584): the extended faces' walls
    // meet at no angle there and the intersection join can leave no solid
    // or one that is not sound; then the arc join, rounding the crease on
    // the outside instead, where it gives a sound solid.
    if (!creased && !sound_solid(*maker, "the intersection join's solid")) {
      ShapePtr arc_copy = detail::working_copy(sheet);
      std::unique_ptr<BRepOffset_MakeOffset> arc = traced_offset(*arc_copy, d, GeomAbs_Arc);
      if (sound_solid(*arc, "the arc join's solid")) {
        maker = std::move(arc);
        copy = arc_copy;
        by_arcs = true;
      }
    }
    const ThickenStep naming("the naming and checks of the thickened solid");
    const TopoDS_Shape result = maker->Shape();
    if (!TopExp_Explorer(result, TopAbs_SOLID).More()) {
      refuse_wall(sheet, wall, "thicken failed; the thickened surface does not close", search, behind);
    }
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(copy->occt());
    const BRepTools_History history(arguments, *maker);
    detail::FaceNamer namer(result);
    bool checked = false;
    bool right_side = true;
    std::vector<std::pair<int, TopoDS_Shape>> far_images;
    // Which faces of the sheet the history gives a far side (mitcad#5488).
    std::vector<bool> far_side(static_cast<std::size_t>(copy->face_count()), false);
    // A face's images: on its surface its near side, else its far side.
    for (int i = 0; i < copy->face_count(); ++i) {
      const std::string face = detail::primary_name(*copy, i);
      const TopoDS_Face& original = copy->face(i);
      for (const TopoDS_Shape& image : images_of(history, original, namer)) {
        if (!namer.contains(image) || namer.named(image)) {
          continue;
        }
        const bool near_side = lies_on(TopoDS::Face(image), original, tolerance);
        if (!near_side) {
          far_side[static_cast<std::size_t>(i)] = true;
          far_images.emplace_back(i, image);
        }
        if (!near_side && !checked) {
          checked = true;
          right_side = along_normal(original, image, wall, side_tolerance);
        }
        if (!face.empty()) {
          namer.add(image, face_name(feature, near_side ? near_role : far_role, face));
        }
      }
    }
    // The walls, from the free edges.
    const detail::EdgeFaces edge_faces(*copy);
    for (int e = 0; e < copy->edge_count(); ++e) {
      const std::vector<int> faces = edge_faces.at(e);
      if (faces.size() != 1) {
        continue;
      }
      const std::string face = detail::primary_name(*copy, faces.front());
      for (const TopoDS_Shape& image : faces_from(history.Generated(copy->edge(e)))) {
        if (!face.empty() && namer.contains(image) && !namer.named(image)) {
          namer.add(image, face_name(feature, "wall", face));
        }
      }
    }
    // The middles of the sheet's free edges and the names of their faces.
    std::vector<std::pair<gp_Pnt, std::string>> free_middles;
    for (int e = 0; e < copy->edge_count(); ++e) {
      const std::vector<int> faces = edge_faces.at(e);
      const std::string face = faces.size() == 1 ? detail::primary_name(*copy, faces.front()) : std::string();
      if (!face.empty() && !BRep_Tool::Degenerated(copy->edge(e))) {
        const BRepAdaptor_Curve curve(copy->edge(e));
        free_middles.emplace_back(curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2), face);
      }
    }
    // What the history did not name: a face on a face of the sheet is its
    // near side, one over it at the wall's distance its far side, others
    // walls.
    for (TopExp_Explorer it(result, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face& image = TopoDS::Face(it.Current());
      if (namer.named(image)) {
        continue;
      }
      std::string name = face_name(feature, "wall");
      // A face of the sheet the image lies on, its middle within that
      // face, first (mitcad#5488): a near side whose middle lies the
      // wall's distance from an earlier face's surface and projects onto
      // its edge (the 2 mm bottom of a U thickened 1 mm outward: its
      // middle 1 mm from a side's plane, at the corner) is its own face's
      // near side, not the earlier face's far side.
      gp_Pnt middle;
      gp_Vec normal;
      const bool has_middle = middle_normal(image, middle, normal);
      for (int i = 0; i < copy->face_count() && has_middle; ++i) {
        const std::string face = detail::primary_name(*copy, i);
        if (!face.empty() && lies_on(image, copy->face(i), tolerance) &&
            contains_point(copy->face(i), middle, tolerance)) {
          name = face_name(feature, near_role, face);
          break;
        }
      }
      for (int i = 0; i < copy->face_count() && name == face_name(feature, "wall"); ++i) {
        const std::string face = detail::primary_name(*copy, i);
        if (face.empty()) {
          continue;
        }
        if (lies_on(image, copy->face(i), tolerance)) {
          name = face_name(feature, near_role, face);
          break;
        }
        if (lies_over(image, copy->face(i), wall, side_tolerance)) {
          if (!checked) {
            checked = true;
            right_side = along_normal(copy->face(i), image, wall, side_tolerance);
          }
          far_images.emplace_back(i, image);
          name = face_name(feature, far_role, face);
          break;
        }
      }
      if (name == face_name(feature, "wall")) {
        // A wall stands on a free edge of the sheet: the face its middle
        // lies on.
        for (const auto& [edge_middle, face] : free_middles) {
          if (contains_point(image, edge_middle, tolerance)) {
            name = face_name(feature, "wall", face);
            break;
          }
        }
      }
      namer.add(image, name);
    }
    if (!right_side) {
      continue;
    }
    // No far side is a face folded over its center of curvature (mitcad#8090):
    // the solid built on it can be sound all the same.
    refuse_folded_images(sheet, far_images, wall, side_tolerance, behind);
    // Every face of the sheet keeps its far side, the solid stays near the
    // sheet and is sound (mitcad#5488, as Offset Surface's checks,
    // mitcad#5408): a thickness that closes a face is refused naming it,
    // not returned as a solid that crosses itself or of untrimmed faces.
    for (int i = 0; i < copy->face_count(); ++i) {
      if (!far_side[static_cast<std::size_t>(i)] && !has_face_over(result, copy->face(i), wall, side_tolerance)) {
        refuse_closed_wall(*copy, i, wall, behind);
      }
    }
    Bnd_Box reach = detail::exact_box(copy->occt());
    reach.Enlarge(detail::kOffsetReach * std::abs(wall) + side_tolerance);
    if (!maker->IsDone() || !detail::box_inside(detail::exact_box(result), reach)) {
      const std::string said = "thicken: the wall is left untrimmed, far larger than the surface: the offsets "
                               "of its faces do not meet at this thickness";
      refuse_wall(sheet, wall, placed_error(said, said + " (the solid reaches far past the surface's box)"),
                  search, behind);
    }
    namer.finish();
    ShapePtr thick = namer.shape();
    bool valid = false;
    {
      const ThickenStep step("the check of the named solid");
      valid = detail::is_valid(thick->occt());
    }
    if (!valid) {
      // The checker's finding, unless the thickness closes a face.
      if (search) {
        const ThickenStep step("the search for a face the thickness closes");
        // (mitcad#7098) As refuse_wall.
        std::exception_ptr invalid;
        try {
          detail::require_valid(thick->occt(), "thicken");
        } catch (const Cancelled&) {
          throw;
        } catch (const std::exception&) {
          invalid = std::current_exception();
        }
        const detail::FailureSoFar so_far(invalid);
        const int closed = closing_face(sheet, wall);
        if (closed >= 0) {
          refuse_closed_wall(sheet, closed, wall, behind);
        }
        refuse_curved_wall(sheet, wall, behind);
      }
      detail::require_valid(thick->occt(), "thicken");
    }
    // The arc join ends its walls on the normals at the free edges' ends.
    CreaseWalls& known = walls != nullptr ? *walls : own_walls;
    known.sheet = copy;
    return by_arcs ? thick : with_exact_ends(feature, *copy, thick, wall, known);
  }
  refuse_wall(sheet, wall, "thicken failed; the wall could not be put on the side asked for", search, behind);
}

// The sheet's parts whose faces are joined through edges, each a shell of
// its faces with their names; empty when the sheet is one part. The
// kernel's offset takes one connected shell (BRepOffset_NotConnectedShell
// otherwise, mitcad#2600): faces that share only a point, as two fans
// lofted from sections that meet at an inner joint of each do (each with
// a degenerated edge there), are parts of their own.
std::vector<ShapePtr> connected_parts(const Shape& sheet) {
  const int count = sheet.face_count();
  std::vector<int> root(static_cast<std::size_t>(count));
  std::iota(root.begin(), root.end(), 0);
  const auto find = [&root](int f) {
    while (root[static_cast<std::size_t>(f)] != f) {
      const int up = root[static_cast<std::size_t>(f)];
      root[static_cast<std::size_t>(f)] = root[static_cast<std::size_t>(up)];
      f = up;
    }
    return f;
  };
  const detail::EdgeFaces edge_faces(sheet);
  for (int e = 0; e < sheet.edge_count(); ++e) {
    if (BRep_Tool::Degenerated(sheet.edge(e))) {
      continue;
    }
    const std::vector<int> faces = edge_faces.at(e);
    for (std::size_t k = 1; k < faces.size(); ++k) {
      root[static_cast<std::size_t>(find(faces[k]))] = find(faces.front());
    }
  }
  std::map<int, std::vector<int>> groups;
  for (int f = 0; f < count; ++f) {
    groups[find(f)].push_back(f);
  }
  if (groups.size() < 2) {
    return {};
  }
  std::vector<ShapePtr> parts;
  for (const auto& [first, members] : groups) {
    BRep_Builder builder;
    TopoDS_Shell shell;
    builder.MakeShell(shell);
    std::vector<Shape::NamedFace> named;
    for (const int f : members) {
      builder.Add(shell, sheet.face(f));
      named.push_back({sheet.face(f), sheet.face_names(f)});
    }
    parts.push_back(std::make_shared<Shape>(shell, named));
  }
  return parts;
}

// Refuses a symmetric Thicken's solid that does not hold the sheet it is made
// from, `half` of the wall to each side (mitcad#8090): the wall is built from
// the half-way sheet, so its own checks do not see the sheet. Of each face a
// point near its middle lies in the solid, and the sheet's box in the solid's,
// but for a tenth of `half`: where a crease ends at a curved free edge, the
// half-way sheet's corner is not exactly behind the sheet's.
void require_sheet_within(const Shape& sheet, const Shape& thick, double half) {
  const ThickenStep step("the check of the solid against the sheet");
  const double tolerance = 1.0e-3 + 1.0e-3 * half;
  std::vector<std::pair<std::unique_ptr<BRepClass3d_SolidClassifier>, bool>> solids;
  for (TopExp_Explorer it(thick.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    auto classifier = std::make_unique<BRepClass3d_SolidClassifier>(it.Current());
    classifier->PerformInfinitePoint(Precision::Confusion());
    const bool inside_out = classifier->State() == TopAbs_IN;
    solids.emplace_back(std::move(classifier), inside_out);
  }
  const auto held = [&](const gp_Pnt& p) {
    for (const auto& [classifier, inside_out] : solids) {
      classifier->Perform(p, tolerance);
      const TopAbs_State state = classifier->State();
      if (state == TopAbs_ON || state == (inside_out ? TopAbs_OUT : TopAbs_IN)) {
        return true;
      }
    }
    return false;
  };
  const auto refuse = [&](int index) {
    const std::string face = index < 0 ? std::string() : detail::primary_name(sheet, index);
    std::vector<ErrorPlace> places;
    if (!face.empty()) {
      places.push_back(face_place(face));
    }
    const std::string said = "thicken: the wall does not lie around the surface at this thickness";
    throw std::runtime_error(placed_error(
        said,
        said + (face.empty() ? std::string(" (the surface's box reaches out of the solid's)")
                             : " (face " + face + " lies outside the solid)"),
        places));
  };
  for (int i = 0; i < sheet.face_count(); ++i) {
    const TopoDS_Face& face = sheet.face(i);
    double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
    BRepTools::UVBounds(face, u1, u2, v1, v2);
    const BRepAdaptor_Surface surface(face, false);
    BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
    bool asked = false;
    bool found = false;
    for (const auto& [s, t] : {std::pair{0.5, 0.5}, {0.3, 0.7}, {0.7, 0.3}, {0.3, 0.3}, {0.7, 0.7}}) {
      const gp_Pnt2d uv(u1 + (u2 - u1) * s, v1 + (v2 - v1) * t);
      if (inside.Perform(uv) != TopAbs_IN) {
        continue;
      }
      asked = true;
      found = held(surface.Value(uv.X(), uv.Y()));
      if (found) {
        break;
      }
    }
    if (asked && !found) {
      refuse(i);
    }
  }
  Bnd_Box room = detail::exact_box(thick.occt());
  room.Enlarge(tolerance + 0.1 * half);
  if (!detail::box_inside(detail::exact_box(sheet.occt()), room)) {
    refuse(-1);
  }
}

// Whether a face of the sheet lies on a surface that is only C0 continuous,
// which the kernel's offset refuses (BRepOffset_C0Geometry).
bool has_c0_face(const Shape& sheet) {
  for (int i = 0; i < sheet.face_count(); ++i) {
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(sheet.face(i));
    if (!surface.IsNull() && surface->Continuity() == GeomAbs_C0) {
      return true;
    }
  }
  return false;
}

ShapePtr joined_solids(const std::vector<ShapePtr>& solids);

// Whether a wall joined from those on the sheet's two sides is one solid that
// holds all of both: where they cross it is smaller than the two, or not one.
bool is_sum_of(const Shape& joined, const Shape& front, const Shape& back) {
  int solids = 0;
  for (TopExp_Explorer it(joined.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  // The integrals of the volumes agree within a few hundred-thousandths.
  constexpr double kSameVolume = 1.0e-4;
  const double apart = volume(front) + volume(back);
  const double together = volume(joined);
  if (tracing_thicken()) {
    thicken_line("the walls on both sides: %d solids joined, %.9g mm3 of %.9g mm3", solids, together, apart);
  }
  return solids == 1 && together >= apart * (1.0 - kSameVolume);
}

// A symmetric Thicken's solid built from the sheet itself: the wall `half`
// thick on each side of it, the two joined along the sheet (mitcad#8125).
// The same solid as from the half-way sheet, without that sheet's surfaces:
// a loft from a trimmed edge is only C1 across the edge's knots, so its
// half-way offset is C0 there, and where two such faces meet at an angle (the
// loft and its mirrored copy) the kernel lengthens them to their meeting line
// with one more knot, on the face's boundary or just beside it, where the face
// cannot be cut. The faces of a free edge's wall come in two, one to a side.
// Refused where the walls cross: the joined solid is then smaller than the
// two, or not one.
ShapePtr thick_from_the_middle(const std::string& feature, const Shape& sheet, double half) {
  const ThickenStep step("the walls on both sides of the sheet, joined");
  const ShapePtr front = thick_solid(feature, sheet, half);
  const ShapePtr back = thick_solid(feature, sheet, -half);
  ShapePtr joined = joined_solids({front, back});
  if (!is_sum_of(*joined, *front, *back)) {
    std::string names;
    std::vector<ErrorPlace> places;
    for (int i = 0; i < sheet.face_count(); ++i) {
      const std::string face = detail::primary_name(sheet, i);
      if (!face.empty()) {
        names += (names.empty() ? "" : ", ") + face;
        places.push_back(face_place(face));
      }
    }
    const std::string said = "thicken: the walls on the two sides of the surface cross at this thickness";
    throw std::runtime_error(placed_error(said, said + " (faces " + names + ")", places));
  }
  return joined;
}

// The walls of a sheet to both sides joined along it, the two parts of a
// wall on one surface made one face; null where they do not join.
ShapePtr joined_along(const CreaseWalls& front, const CreaseWalls& back) {
  const ThickenStep step("the two sides joined along the sheet");
  std::string why;
  const std::optional<detail::JoinedSides> joined = detail::joined_sides(
      {front.sheet->occt(), front.solid->occt()}, {back.sheet->occt(), back.solid->occt()}, why);
  if (!joined) {
    if (tracing_thicken()) {
      thicken_line("the two sides are not joined: %s", why.c_str());
    }
    return nullptr;
  }
  detail::FaceNamer namer(joined->solid);
  for (const detail::JoinedSides::Face& face : joined->faces) {
    const Shape& side = face.side == 0 ? *front.solid : *back.solid;
    namer.add(face.face, unnumbered(side.names_of_face(face.from)), -1);
  }
  namer.finish();
  return namer.shape();
}

// A symmetric Thicken's solid over a sheet whose free edges cross its sharp
// creases at an angle (mitcad#8161): made from the sheet to each side, where
// the walls' ends are known exactly. The free edges of the half-way sheet
// already end apart at its creases, and the wall from there kept those steps.
// So is one with a corner of its outline where several creases end (W-676).
// Null where a side has no exact ends or the sides do not join: then the
// half-way sheet's wall says what is wrong.
ShapePtr thick_across_creases(const std::string& feature, const Shape& sheet, double half) {
  if ((!detail::crosses_obliquely(detail::crease_crossings(sheet.occt())) &&
       !detail::ends_creases_at_a_corner(sheet.occt())) ||
      creases_tangent_at_ends(sheet)) {
    return nullptr;
  }
  const ThickenStep step("the walls on both sides of the creased sheet, joined");
  try {
    CreaseWalls front;
    front.solid = thick_solid(feature, sheet, half, 0.0, &front);
    if (!front.exact) {
      return nullptr;
    }
    CreaseWalls back;
    back.surfaces = front.surfaces;
    back.solid = thick_solid(feature, sheet, -half, 0.0, &back);
    if (!back.exact) {
      return nullptr;
    }
    ShapePtr whole = joined_along(front, back);
    if (!whole || !is_sum_of(*whole, *front.solid, *back.solid)) {
      return nullptr;
    }
    return whole;
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception& error) {
    if (tracing_thicken()) {
      thicken_line("the walls on both sides of the creased sheet: %s", error.what());
    }
    return nullptr;
  }
}

// One connected part of a sheet thickened (thicken() says how).
ShapePtr thick_part(const std::string& feature, const Shape& sheet, double thickness, bool symmetric) {
  trace_sheet(sheet, "the sheet");
  // Faces C0 by their knots alone made smooth (mitcad#2584); the kernel's
  // offset refuses C0 faces, the half-way one of a symmetric wall too
  // (mitcad#8125).
  ShapePtr ready;
  {
    const ThickenStep step("the faces on their own ranges");
    ready = on_own_ranges(sheet, true);
  }
  if (ready) {
    trace_sheet(*ready, "the sheet on its faces' own ranges");
  }
  const Shape& start = ready ? *ready : sheet;
  if (!symmetric) {
    return thick_solid(feature, start, thickness);
  }
  const double half = std::abs(thickness) / 2;
  if (const ShapePtr thick = thick_across_creases(feature, start, half)) {
    require_sheet_within(sheet, *thick, half);
    return thick;
  }
  // The half-way sheet of one whose free edges cross its creases at an angle
  // has a step at each of them, over which the kernel's arc join crashed
  // (mitcad#8161): the sides themselves come first there too.
  if (detail::crosses_obliquely(detail::crease_crossings(start.occt()))) {
    try {
      const ShapePtr thick = thick_from_the_middle(feature, start, half);
      require_sheet_within(sheet, *thick, half);
      return thick;
    } catch (const Cancelled&) {
      throw;
    } catch (const std::exception& error) {
      if (tracing_thicken()) {
        thicken_line("the walls on both sides of the creased sheet: %s", error.what());
      }
    }
  }
  // Half the wall behind the faces, then the whole wall from there.
  // Over creases that run out into tangencies at both ends the half-way
  // offset too is joined by arcs (mitcad#5672; thick_solid says why).
  ShapePtr back;
  {
    const ThickenStep step("the offset of the sheet by half the thickness");
    back = offset_sheet(start, -half, creases_tangent_at_ends(start) ? GeomAbs_Arc : GeomAbs_Intersection);
  }
  ShapePtr smooth;
  ShapePtr lowered;
  ShapePtr pieces;
  {
    const ThickenStep step("the half-way sheet's faces on their own ranges and split at creases");
    smooth = on_own_ranges(*back);
    // Bases smooth across knots the split would only drop (mitcad#5672).
    lowered = offset_bases_lowered(smooth ? *smooth : *back);
    if (!lowered) {
      lowered = smooth;
    }
    pieces = split_at_creases(lowered ? *lowered : *back);
  }
  const Shape& ranged = lowered ? *lowered : *back;
  const Shape& half_way = pieces ? *pieces : ranged;
  trace_sheet(half_way, "the half-way sheet");
  // The kernel refuses a half-way sheet that is still C0 somewhere, though
  // the sheet itself is not (mitcad#8125): the wall is made from the sheet.
  if (!has_c0_face(half_way)) {
    try {
      const ShapePtr thick = thick_solid(feature, half_way, 2 * half, half);
      require_sheet_within(sheet, *thick, half);
      return thick;
    } catch (const Cancelled&) {
      throw;
    } catch (const std::exception& error) {
      // A half-way sheet that was not cut says what is wrong with the wall.
      // One that was can fail for its cuts alone.
      if (!pieces) {
        throw;
      }
      if (tracing_thicken()) {
        thicken_line("the wall from the half-way sheet's pieces: %s", error.what());
      }
    }
  }
  const ShapePtr thick = thick_from_the_middle(feature, start, half);
  require_sheet_within(sheet, *thick, half);
  return thick;
}

// The solids of a sheet's parts joined into one body, their faces keeping
// their names: parts touching at a point stay solids of their own there.
ShapePtr joined_solids(const std::vector<ShapePtr>& solids) {
  NCollection_List<TopoDS_Shape> arguments;
  NCollection_List<TopoDS_Shape> tools;
  arguments.Append(solids.front()->occt());
  for (std::size_t i = 1; i < solids.size(); ++i) {
    tools.Append(solids[i]->occt());
  }
  BRepAlgoAPI_Fuse fuse;
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  fuse.Build();
  if (!fuse.IsDone() || fuse.HasErrors()) {
    throw std::runtime_error("thicken failed; the thickened parts of the surface could not be joined");
  }
  detail::FaceNamer namer(fuse.Shape());
  for (const ShapePtr& solid : solids) {
    namer.carry(fuse, *solid);
  }
  namer.finish();
  ShapePtr joined = namer.shape();
  detail::require_valid(joined->occt(), "thicken");
  return joined;
}

} // namespace

std::vector<ShapePtr> patch_regions(const std::string& feature, const Frame& frame,
                                    const std::vector<Region>& regions) {
  if (regions.empty()) {
    throw std::invalid_argument("patch: no regions");
  }
  return detail::run("patch", [&] {
    std::vector<ShapePtr> patches;
    for (const Region& region : regions) {
      const ProfileFace profile = make_profile(frame, region);
      const TopoDS_Shell shell = shell_of(profile.face);
      const std::string face = face_name(feature, "patch", region.name);
      auto patch = std::make_shared<Shape>(shell, std::vector<Shape::NamedFace>{{profile.face, {face}}});
      std::vector<Shape::NamedOpenEdge> sources;
      for (const auto& [edge, segment] : profile.edges) {
        sources.push_back({edge, {make_open_edge_name(face, segment)}});
      }
      patch->set_open_edge_names(sources);
      patches.push_back(std::move(patch));
    }
    return patches;
  });
}

std::vector<OpenBoundary> open_boundaries(const Shape& body) {
  return detail::run("open boundaries", [&] {
    std::vector<OpenBoundary> boundaries;
    const detail::EdgeFaces edge_faces(body);
    for (const std::vector<int>& loop : free_loops(body)) {
      OpenBoundary boundary;
      boundary.faces = loop_faces(body, edge_faces, loop);
      for (const int e : loop) {
        sample_edge(body.edge(e), boundary.points);
      }
      boundary.closed = closes(body, loop);
      boundaries.push_back(std::move(boundary));
    }
    return boundaries;
  });
}

std::vector<OpenBoundaryEdges> open_boundary_edges(const Shape& body) { return open_boundary_index(body)->boundaries; }

std::shared_ptr<const OpenBoundaryIndex> open_boundary_index(const Shape& body) {
  if (auto kept = std::static_pointer_cast<const OpenBoundaryIndex>(body.kept_openings())) {
    return kept;
  }
  std::shared_ptr<const OpenBoundaryIndex> made = detail::run("open boundaries", [&] {
    auto index = std::make_shared<OpenBoundaryIndex>();
    index->of_edge.assign(static_cast<std::size_t>(body.edge_count()), -1);
    const detail::EdgeFaces edge_faces(body);
    std::map<NameList, int> along; // how many boundaries run along these faces so far
    for (std::vector<int>& loop : free_loops(body)) {
      OpenBoundaryEdges boundary;
      boundary.faces = loop_faces(body, edge_faces, loop);
      boundary.edges = std::move(loop);
      for (const int e : boundary.edges) {
        index->of_edge[static_cast<std::size_t>(e)] = static_cast<int>(index->boundaries.size());
      }
      index->among_same_faces.push_back(along[boundary.faces]++);
      index->boundaries.push_back(std::move(boundary));
    }
    return std::shared_ptr<const OpenBoundaryIndex>(std::move(index));
  });
  body.keep_openings(made);
  return made;
}

ShapePtr patch_loop(const std::string& feature, const Shape& body, const PatchLoop& loop) {
  detail::require_surfaces(body.occt(), "patch");
  for (const gp_Pnt& p : loop.points) {
    detail::require_finite("a point of the patch", p.X() + p.Y() + p.Z());
  }
  return detail::run("patch", [&] {
    // The fill and the planar face give the edges they bound curves on
    // their surfaces: they work on a copy.
    const ShapePtr copy = detail::working_copy(body);
    const std::vector<int> edges = loop_edges(*copy, loop);
    // Sketch curves beside the edges (mitcad#1972), joined to their ends.
    const std::vector<TopoDS_Edge> curves = curve_edges(*copy, edges, loop.curves);
    std::vector<TopoDS_Edge> all;
    for (const int e : edges) {
      all.push_back(copy->edge(e));
    }
    all.insert(all.end(), curves.begin(), curves.end());
    if (!closes(all)) {
      throw std::invalid_argument(curves.empty() ? "the edges of the patch do not close up into one loop"
                                                 : "the edges and sketch curves of the patch do not close up "
                                                   "into one loop");
    }
    std::vector<Continuity> orders(edges.size(), loop.continuity);
    for (const auto& [name, continuity] : loop.edge_continuity) {
      for (const int e : copy->find_edges(name)) {
        const auto at = std::find(edges.begin(), edges.end(), e);
        if (at == edges.end()) {
          const std::string why = " has a continuity of its own but is not an edge of the loop";
          throw std::invalid_argument(edge_error(name, "an edge" + why, "edge " + name + why));
        }
        orders[static_cast<std::size_t>(at - edges.begin())] = continuity;
      }
    }
    const bool plain = loop.points.empty() &&
                       std::all_of(orders.begin(), orders.end(), [](Continuity c) { return c == Continuity::G0; });
    NCollection_List<TopoDS_Shape> list;
    for (const TopoDS_Edge& edge : all) {
      list.Append(edge);
    }
    BRepBuilderAPI_MakeWire wire;
    wire.Add(list);
    if (!wire.IsDone() || !BRep_Tool::IsClosed(wire.Wire())) {
      throw std::invalid_argument("the edges of the patch do not make one closed loop");
    }
    // Every curve in it too: one loop, not a loop of edges and a closed
    // chain of curves beside it.
    int in_wire = 0;
    for (TopExp_Explorer it(wire.Wire(), TopAbs_EDGE); it.More(); it.Next()) {
      ++in_wire;
    }
    if (!curves.empty() && in_wire != static_cast<int>(all.size())) {
      throw std::invalid_argument("the edges of the patch do not make one closed loop");
    }
    TopoDS_Face face;
    if (plain) {
      // A loop in a plane is filled by the plane.
      BRepBuilderAPI_MakeFace planar(wire.Wire(), true);
      if (planar.IsDone()) {
        face = planar.Face();
      }
    }
    if (face.IsNull()) {
      const detail::EdgeFaces edge_faces(*copy);
      BRepOffsetAPI_MakeFilling filling(3, 15, 2, false, 1.0e-5, 1.0e-4, 1.0e-2, 0.1, 8, 9);
      // The plate is approximated by at most 9 patches of degree 8, checked
      // for distance only: next to a sharp turn of a G1 or G2 edge chain
      // (two tangent edges meeting in line and bending opposite ways) that
      // turned the normal by up to 0.02 rad within a patch of the joint.
      // Port patch 4214: where it turns the plate's normal along such an
      // edge by more than kPatchKeptTangency, it is made again with patches
      // cut there; a patch that keeps its tangency is as before
      // (mitcad#4222, as Boundary Surface's fill, mitcad#4214).
      filling.SetApproxG1Tolerance(kPatchKeptTangency);
      for (std::size_t i = 0; i < edges.size(); ++i) {
        const TopoDS_Edge& edge = copy->edge(edges[i]);
        if (orders[i] == Continuity::G0) {
          filling.Add(edge, GeomAbs_C0, true);
          continue;
        }
        const std::vector<int> faces = edge_faces.at(edges[i]);
        if (faces.size() != 1) {
          const std::string& name = copy->edge_name(edges[i]);
          throw std::invalid_argument(edge_error(name,
                                                 "unsupported: g1 and g2 need the one face beside an edge; an "
                                                 "edge lies between two faces",
                                                 "unsupported: g1 and g2 need the one face beside an edge; edge " +
                                                     name + " lies between two faces"));
        }
        filling.Add(edge, copy->face(faces.front()), order_of(orders[i]), true);
      }
      // The patch only passes through the sketch curves.
      for (const TopoDS_Edge& edge : curves) {
        filling.Add(edge, GeomAbs_C0, true);
      }
      for (const gp_Pnt& p : loop.points) {
        filling.Add(p);
      }
      detail::build(filling);
      if (!filling.IsDone()) {
        throw std::runtime_error("the loop could not be filled");
      }
      face = TopoDS::Face(filling.Shape());
    }
    return std::make_shared<Shape>(shell_of(face),
                                   std::vector<Shape::NamedFace>{{face, {face_name(feature, "patch")}}});
  });
}

ShapePtr stitch(const std::vector<const Shape*>& shapes, double tolerance) {
  if (shapes.empty()) {
    throw std::invalid_argument("stitch: nothing to stitch");
  }
  if (!(tolerance >= 0.0) || !std::isfinite(tolerance)) {
    throw std::invalid_argument("stitch: the tolerance must not be negative");
  }
  for (const Shape* shape : shapes) {
    detail::require_surfaces(shape->occt(), "stitch");
  }
  return detail::run("stitch", [&] {
    // The sewing gives the faces it sews new edges: it works on copies,
    // made together so that what the inputs share stays shared.
    std::vector<TopoDS_Shape> inputs;
    for (const Shape* shape : shapes) {
      inputs.push_back(shape->occt());
    }
    const detail::InputCopy copy(inputs);
    BRepBuilderAPI_Sewing sewing(tolerance > 0.0 ? tolerance : kSewing);
    for (std::size_t i = 0; i < inputs.size(); ++i) {
      sewing.Add(copy.shape(i));
    }
    detail::interruptible([&](const Message_ProgressRange& range) { sewing.Perform(range); });
    const TopoDS_Shape sewn = sewing.SewedShape();
    if (sewn.IsNull()) {
      throw std::runtime_error("the faces could not be sewn");
    }
    update_sewn_edge_tolerances(sewing, sewn);
    // Several bodies none of which was sewn to another, one of them closed
    // (a solid, which has no open edges), would come out as a solid taken
    // for one body with pieces it does not touch (mitcad#4246): refused.
    // Surface bodies alone are gathered into one body as before.
    if (inputs.size() > 1 && std::any_of(inputs.begin(), inputs.end(), is_closed) &&
        !joins_inputs(sewing, copy, inputs.size(), sewn)) {
      throw std::invalid_argument(kNothingSewn);
    }
    // Closed shells become solids; open shells and loose faces stay.
    BRep_Builder builder;
    TopoDS_Compound all;
    builder.MakeCompound(all);
    std::vector<TopoDS_Shape> parts;
    for (TopExp_Explorer it(sewn, TopAbs_SHELL); it.More(); it.Next()) {
      const TopoDS_Shell& shell = TopoDS::Shell(it.Current());
      TopoDS_Shape part = shell;
      if (BRep_Tool::IsClosed(shell)) {
        BRepBuilderAPI_MakeSolid make(shell);
        if (make.IsDone()) {
          TopoDS_Solid solid = make.Solid();
          BRepLib::OrientClosedSolid(solid);
          part = solid;
        }
      }
      parts.push_back(part);
    }
    for (TopExp_Explorer it(sewn, TopAbs_FACE, TopAbs_SHELL); it.More(); it.Next()) {
      parts.push_back(it.Current());
    }
    for (const TopoDS_Shape& part : parts) {
      builder.Add(all, part);
    }
    const TopoDS_Shape result = parts.size() == 1 ? parts.front() : TopoDS_Shape(all);
    detail::FaceNamer namer(result);
    // The faces were added as sub-shapes of the inputs: their images are
    // the sewing's modified sub-shapes. A sewn face keeps its surface (the
    // copy shares the input's geometry), which finds the faces the
    // history does not.
    std::map<const Geom_Surface*, const NameList*> by_surface;
    std::map<const Geom_Surface*, int> surface_uses;
    for (std::size_t s = 0; s < shapes.size(); ++s) {
      const Shape& input = *shapes[s];
      for (int f = 0; f < input.face_count(); ++f) {
        TopLoc_Location location;
        const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(input.face(f), location);
        ++surface_uses[surface.get()];
        if (input.face_names(f).empty()) {
          continue;
        }
        by_surface[surface.get()] = &input.face_names(f);
        const TopoDS_Shape face = copy.of(input.face(f));
        const TopoDS_Shape image =
            sewing.IsModifiedSubShape(face) ? sewing.ModifiedSubShape(face) : face;
        if (namer.contains(image) && !namer.named(image)) {
          namer.add(image, input.face_names(f), -1);
        }
      }
    }
    for (TopExp_Explorer it(result, TopAbs_FACE); it.More(); it.Next()) {
      if (namer.named(it.Current())) {
        continue;
      }
      TopLoc_Location location;
      const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(TopoDS::Face(it.Current()), location);
      const auto found = by_surface.find(surface.get());
      if (found != by_surface.end() && surface_uses[surface.get()] == 1) {
        namer.add(it.Current(), *found->second, -1);
      }
    }
    namer.finish();
    return namer.shape();
  });
}

ShapePtr faces_sheet(const Shape& body, const std::vector<std::string>& faces) {
  detail::require_surfaces(body.occt(), "thicken");
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  std::vector<Shape::NamedFace> named;
  for (const int f : detail::resolve_faces(body, faces)) {
    builder.Add(shell, body.face(f));
    named.push_back({body.face(f), body.face_names(f)});
  }
  return std::make_shared<Shape>(shell, named);
}

ShapePtr thicken(const std::string& feature, const Shape& sheet, double thickness, bool symmetric) {
  detail::require_finite("the thickness", thickness);
  if (thickness == 0.0) {
    throw std::invalid_argument("thicken: the thickness must not be zero");
  }
  detail::require_surfaces(sheet.occt(), "thicken");
  if (TopExp_Explorer(sheet.occt(), TopAbs_SOLID).More()) {
    throw std::invalid_argument("thicken: the body is a solid; only surface bodies are thickened");
  }
  if (sheet.face_count() == 0) {
    throw std::invalid_argument("thicken: the body has no faces");
  }
  return detail::run("thicken", [&] {
    const ThickenStep step(std::string("thicken by ") + std::to_string(thickness) + " mm" +
                           (symmetric ? ", symmetric" : ""));
    // A sheet of parts that touch at points only (two fans lofted from
    // sections that meet midway, mitcad#2600): each part thickened on its
    // own, the solids joined.
    const std::vector<ShapePtr> parts = connected_parts(sheet);
    if (parts.empty()) {
      return thick_part(feature, sheet, thickness, symmetric);
    }
    std::vector<ShapePtr> solids;
    for (const ShapePtr& part : parts) {
      solids.push_back(thick_part(feature, *part, thickness, symmetric));
    }
    return joined_solids(solids);
  });
}

// The surface modelling features' openings (mitcad#455, free_loops.hpp).
std::vector<std::vector<int>> detail::free_edge_loops(const Shape& body) { return free_loops(body); }

} // namespace mitcad::geometry
