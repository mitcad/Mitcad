// SPDX-License-Identifier: MIT
#include "face_join.hpp"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <iterator>
#include <limits>
#include <map>
#include <optional>
#include <set>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

#include <BOPAlgo_BuilderFace.hxx>
#include <BOPTools_AlgoTools3D.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Edge.hxx>
#include <BRepCheck_Status.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRepTools_ReShape.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_CurveRepresentation.hxx>
#include <BRep_TEdge.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Bnd_Box2d.hxx>
#include <ElSLib.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom2dAPI_InterCurveCurve.hxx>
#include <Geom2dConvert.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Plane.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <IntRes2d_IntersectionPoint.hxx>
#include <IntTools_Context.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_HSequence.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_Edge.hxx>
#include <ShapeAnalysis_FreeBounds.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeExtend_Status.hxx>
#include <ShapeFix_Face.hxx>
#include <ShapeUpgrade_ShapeDivideClosed.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax3.hxx>
#include <gp_Ax1.hxx>
#include <gp_Circ.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <gp_Trsf2d.hxx>
#include <gp.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "history.hpp"
#include "mitcad/geometry/naming.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
occ::handle<Geom_Surface> one_surface(const std::vector<occ::handle<Geom_Surface>>& pieces);

namespace {

// Whether MITCAD_IMPORT_TRACE is set (the import's trace).
bool import_trace_on() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_IMPORT_TRACE") != 0 || value == nullptr) {
      return false;
    }
    std::free(value);
    return true;
#else
    return std::getenv("MITCAD_IMPORT_TRACE") != nullptr;
#endif
  }();
  return on;
}

// (mitcad#5884) Whether MITCAD_JOIN_SPLINE_PIECES_SAME_U=1 is set, for
// comparisons: a rounding face's pieces on B-spline surfaces of their own
// are joined only where their ranges of u are the same (spline_goes_on), as
// before mitcad#5334 and mitcad#5267 mapped other ranges onto each other.
bool join_spline_pieces_same_u_only() {
  static const bool on = [] {
    std::string named;
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_JOIN_SPLINE_PIECES_SAME_U") == 0 && value != nullptr) {
      named = value;
      std::free(value);
    }
#else
    if (const char* value = std::getenv("MITCAD_JOIN_SPLINE_PIECES_SAME_U")) {
      named = value;
    }
#endif
    return named == "1";
  }();
  return on;
}

using AncestorMap =
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// How near two ends of p-curves must lie to follow each other in a loop.
constexpr double kChain = 1.0e-6;

// One use of an edge by a piece: as the piece (taken forward) has it, with
// its curve on the surface moved into the joined face's periods.
struct Use {
  TopoDS_Edge edge;
  occ::handle<Geom2d_Curve> pcurve;
  double first = 0.0;
  double last = 0.0;
  gp_Pnt2d start;
  gp_Pnt2d end;
};

// A p-curve trimmed to its edge's range, as a B-spline.
occ::handle<Geom2d_BSplineCurve> spline_2d(const occ::handle<Geom2d_Curve>& c, double first, double last) {
  return Geom2dConvert::CurveToBSplineCurve(new Geom2d_TrimmedCurve(c, first, last));
}

occ::handle<Geom_BSplineCurve> spline_3d(const occ::handle<Geom_Curve>& c, double first, double last) {
  return GeomConvert::CurveToBSplineCurve(new Geom_TrimmedCurve(c, first, last));
}

// The pieces `group` (forward faces on one surface) joined into one face,
// or a null face where their boundary does not make closed loops.
TopoDS_Face join_faces(const std::vector<TopoDS_Face>& group) {
  TopLoc_Location location;
  std::vector<occ::handle<Geom_Surface>> surfaces;
  for (const TopoDS_Face& piece : group) {
    surfaces.push_back(BRep_Tool::Surface(piece, location));
  }
  const occ::handle<Geom_Surface> surface = one_surface(surfaces);
  if (surface.IsNull()) {
    return TopoDS_Face();
  }
  // The pieces each edge is used by, and how often.
  NCollection_IndexedDataMap<TopoDS_Shape, std::vector<std::size_t>, TopTools_ShapeMapHasher> users;
  for (std::size_t p = 0; p < group.size(); ++p) {
    for (TopExp_Explorer e(group[p], TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Shape edge = e.Current().Oriented(TopAbs_FORWARD);
      if (!users.Contains(edge)) {
        users.Add(edge, {});
      }
      users.ChangeFromKey(edge).push_back(p);
    }
  }
  // An edge between two pieces (once in each) is inside the joined face;
  // the others (also an edge twice in one piece, its seam) bound it.
  const auto inside = [&](const TopoDS_Shape& edge) {
    const std::vector<std::size_t>& by = users.FindFromKey(edge.Oriented(TopAbs_FORWARD));
    return by.size() == 2 && by[0] != by[1];
  };
  // The pieces' offsets in the surface's periods: a piece across an inside
  // edge from another lies where its curve of that edge meets the other's.
  const double uperiod = surface->IsUPeriodic() ? surface->UPeriod() : 0.0;
  const double vperiod = surface->IsVPeriodic() ? surface->VPeriod() : 0.0;
  const auto in_periods = [&](const gp_Vec2d& d) {
    return gp_Vec2d(uperiod > 0.0 ? uperiod * std::round(d.X() / uperiod) : 0.0,
                    vperiod > 0.0 ? vperiod * std::round(d.Y() / vperiod) : 0.0);
  };
  const auto middle_on = [](const TopoDS_Edge& edge, const TopoDS_Face& face) {
    double f = 0.0, l = 0.0;
    const occ::handle<Geom2d_Curve> c = BRep_Tool::CurveOnSurface(edge, face, f, l);
    return c.IsNull() ? std::optional<gp_Pnt2d>() : std::optional<gp_Pnt2d>(c->Value(0.5 * (f + l)));
  };
  std::vector<std::optional<gp_Vec2d>> offset(group.size());
  offset[0] = gp_Vec2d(0.0, 0.0);
  for (bool more = true; more;) {
    more = false;
    for (int k = 1; k <= users.Extent(); ++k) {
      const TopoDS_Edge edge = TopoDS::Edge(users.FindKey(k));
      if (!inside(edge)) {
        continue;
      }
      const std::size_t a = users.FindFromIndex(k)[0];
      const std::size_t b = users.FindFromIndex(k)[1];
      if (offset[a].has_value() == offset[b].has_value()) {
        continue;
      }
      const std::size_t known = offset[a] ? a : b;
      const std::size_t other = offset[a] ? b : a;
      TopoDS_Edge on_known, on_other;
      for (TopExp_Explorer e(group[known], TopAbs_EDGE); e.More(); e.Next()) {
        if (e.Current().IsSame(edge)) {
          on_known = TopoDS::Edge(e.Current());
        }
      }
      for (TopExp_Explorer e(group[other], TopAbs_EDGE); e.More(); e.Next()) {
        if (e.Current().IsSame(edge)) {
          on_other = TopoDS::Edge(e.Current());
        }
      }
      const auto pk = middle_on(on_known, group[known]);
      const auto po = middle_on(on_other, group[other]);
      if (!pk || !po) {
        return TopoDS_Face();
      }
      const gp_Vec2d d(*po, pk->Translated(*offset[known]));
      if (uperiod <= 0.0 && vperiod <= 0.0 && d.Magnitude() > kChain) {
        return TopoDS_Face();
      }
      offset[other] = in_periods(d);
      more = true;
    }
  }
  for (const auto& o : offset) {
    if (!o) {
      return TopoDS_Face();
    }
  }
  // Pieces round a whole period of the surface (a loft's side round the
  // whole section, mitcad#2300): the edge where they come round to the first
  // again lies a period apart on its two sides, with the pieces' offsets.
  // It stays, as the joined face's seam (both its curves); the boundary's
  // loops then close. Any other gap: no face.
  ShapeMap wrapped;
  for (int k = 1; k <= users.Extent(); ++k) {
    const TopoDS_Edge edge = TopoDS::Edge(users.FindKey(k));
    if (!inside(edge)) {
      continue;
    }
    const std::size_t a = users.FindFromIndex(k)[0];
    const std::size_t b = users.FindFromIndex(k)[1];
    TopoDS_Edge on_a, on_b;
    for (TopExp_Explorer e(group[a], TopAbs_EDGE); e.More(); e.Next()) {
      if (e.Current().IsSame(edge)) {
        on_a = TopoDS::Edge(e.Current());
      }
    }
    for (TopExp_Explorer e(group[b], TopAbs_EDGE); e.More(); e.Next()) {
      if (e.Current().IsSame(edge)) {
        on_b = TopoDS::Edge(e.Current());
      }
    }
    const auto pa = middle_on(on_a, group[a]);
    const auto pb = middle_on(on_b, group[b]);
    if (!pa || !pb) {
      return TopoDS_Face();
    }
    const gp_Vec2d gap(pb->Translated(*offset[b]), pa->Translated(*offset[a]));
    if (gap.Magnitude() <= kChain) {
      continue;
    }
    const gp_Vec2d whole = in_periods(gap);
    if (whole.Magnitude() <= 0.0 || (gap - whole).Magnitude() > kChain) {
      return TopoDS_Face();
    }
    wrapped.Add(edge);
  }
  const auto bounds = [&](const TopoDS_Shape& edge) { return !inside(edge) || wrapped.Contains(edge); };
  // The boundary's uses, their curves moved by their pieces' offsets.
  std::vector<Use> uses;
  double tolerance = 0.0;
  for (std::size_t p = 0; p < group.size(); ++p) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(group[p]));
    for (TopExp_Explorer e(group[p], TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (!bounds(edge)) {
        continue;
      }
      Use use;
      use.edge = edge;
      occ::handle<Geom2d_Curve> c = BRep_Tool::CurveOnSurface(edge, group[p], use.first, use.last);
      if (c.IsNull()) {
        return TopoDS_Face();
      }
      if (offset[p]->Magnitude() > 0.0) {
        c = occ::down_cast<Geom2d_Curve>(c->Translated(*offset[p]));
      }
      use.pcurve = c;
      const gp_Pnt2d a = c->Value(use.first);
      const gp_Pnt2d b = c->Value(use.last);
      const bool forward = edge.Orientation() != TopAbs_REVERSED;
      use.start = forward ? a : b;
      use.end = forward ? b : a;
      uses.push_back(use);
    }
  }
  // The loops: each use followed by the one that starts where it ends.
  BRep_Builder builder;
  TopoDS_Face joined;
  builder.MakeFace(joined, surface, location, tolerance);
  std::vector<bool> used(uses.size(), false);
  for (std::size_t s = 0; s < uses.size(); ++s) {
    if (used[s]) {
      continue;
    }
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    std::size_t at = s;
    while (true) {
      used[at] = true;
      builder.Add(wire, uses[at].edge);
      if (uses[at].end.Distance(uses[s].start) < kChain) {
        break;
      }
      std::size_t next = uses.size();
      double best = kChain;
      for (std::size_t k = 0; k < uses.size(); ++k) {
        const double d = uses[k].start.Distance(uses[at].end);
        if (!used[k] && d < best) {
          best = d;
          next = k;
        }
      }
      if (next == uses.size()) {
        return TopoDS_Face();
      }
      at = next;
    }
    wire.Closed(true);
    builder.Add(joined, wire);
  }
  // The boundary's curves on the joined face (both of a seam's).
  for (std::size_t k = 0; k < uses.size(); ++k) {
    std::size_t twin = uses.size();
    for (std::size_t j = 0; j < uses.size(); ++j) {
      if (j != k && uses[j].edge.IsSame(uses[k].edge)) {
        twin = j;
      }
    }
    const TopoDS_Edge edge = TopoDS::Edge(uses[k].edge.Oriented(TopAbs_FORWARD));
    const double edge_tolerance = BRep_Tool::Tolerance(edge);
    if (twin == uses.size()) {
      builder.UpdateEdge(edge, uses[k].pcurve, joined, edge_tolerance);
    } else if (uses[k].edge.Orientation() == TopAbs_FORWARD) {
      builder.UpdateEdge(edge, uses[k].pcurve, uses[twin].pcurve, joined, edge_tolerance);
    } else {
      continue;
    }
    builder.Range(edge, joined, uses[k].first, uses[k].last);
  }
  return joined;
}

// The B-splines `pieces`, each starting where the one before ends, joined
// into one: each moved along its parameter to start where the one before
// ends, the joints of the degree's multiplicity (where the pieces meet, the
// one before's end kept), each piece's parameter scaled by its `scales`
// (see speed_scales). Curves of one run in 3D and on faces, of the same
// parameters piece by piece, are joined with the same parameters. Null for
// rational pieces, but with `rational_too` (mitcad#5884): then each piece's
// weights are scaled by one factor to meet the one before's at the joint,
// which leaves each piece's curve as it was.
template <class Curve, class Point>
occ::handle<Curve> concatenated(std::vector<occ::handle<Curve>> pieces, const std::vector<double>& scales,
                                bool rational_too = false) {
  int degree = 0;
  bool rational = false;
  for (const occ::handle<Curve>& c : pieces) {
    if (c->IsRational() && !rational_too) {
      return nullptr;
    }
    rational = rational || c->IsRational();
    degree = std::max(degree, c->Degree());
  }
  std::vector<Point> poles;
  std::vector<double> weights;
  std::vector<double> knots;
  std::vector<int> multiplicities;
  for (std::size_t k = 0; k < pieces.size(); ++k) {
    occ::handle<Curve>& c = pieces[k];
    if (c->Degree() < degree) {
      c->IncreaseDegree(degree);
    }
    const int from = k == 0 ? 1 : 2;
    const double start = k == 0 ? c->Knot(1) : knots.back();
    const double scale = scales[k];
    if (k > 0) {
      multiplicities.back() = degree;
    }
    const double factor = k == 0 ? 1.0 : weights.back() / c->Weight(1);
    for (int i = from; i <= c->NbPoles(); ++i) {
      poles.push_back(c->Pole(i));
      weights.push_back(factor * c->Weight(i));
    }
    for (int i = from; i <= c->NbKnots(); ++i) {
      knots.push_back(start + scale * (c->Knot(i) - c->Knot(1)));
      multiplicities.push_back(c->Multiplicity(i));
    }
  }
  NCollection_Array1<Point> pole_array(1, static_cast<int>(poles.size()));
  NCollection_Array1<double> weight_array(1, static_cast<int>(poles.size()));
  NCollection_Array1<double> knot_array(1, static_cast<int>(knots.size()));
  NCollection_Array1<int> multiplicity_array(1, static_cast<int>(knots.size()));
  for (std::size_t i = 0; i < poles.size(); ++i) {
    pole_array.SetValue(static_cast<int>(i) + 1, poles[i]);
    weight_array.SetValue(static_cast<int>(i) + 1, weights[i]);
  }
  for (std::size_t i = 0; i < knots.size(); ++i) {
    knot_array.SetValue(static_cast<int>(i) + 1, knots[i]);
    multiplicity_array.SetValue(static_cast<int>(i) + 1, multiplicities[i]);
  }
  if (rational) {
    return new Curve(pole_array, weight_array, knot_array, multiplicity_array, degree);
  }
  return new Curve(pole_array, knot_array, multiplicity_array, degree);
}

// The scales of the pieces' parameters (the first's 1) under which the
// curve they join keeps its speed across each joint, as one curve swept at
// one pace does: pieces of a turn's part each, each of its own parameter
// range, would otherwise join into a curve whose speed jumps at the joints,
// tangent but not smooth in its parameter, along which a rounding's guide
// is not taken as one (mitcad#343).
std::vector<double> speed_scales(const std::vector<occ::handle<Geom_BSplineCurve>>& pieces) {
  std::vector<double> scales(pieces.size(), 1.0);
  for (std::size_t k = 1; k < pieces.size(); ++k) {
    gp_Pnt p;
    gp_Vec before, after;
    pieces[k - 1]->D1(pieces[k - 1]->LastParameter(), p, before);
    pieces[k]->D1(pieces[k]->FirstParameter(), p, after);
    const double end_speed = before.Magnitude() / scales[k - 1];
    scales[k] = end_speed > gp::Resolution() && after.Magnitude() > gp::Resolution()
                    ? after.Magnitude() / end_speed
                    : scales[k - 1];
  }
  return scales;
}

// Whether two edges meet tangentially at a vertex they share.
bool tangent_at(const TopoDS_Edge& a, const TopoDS_Edge& b, const TopoDS_Vertex& v, double angle = 1.0e-6) {
  const auto direction = [&](const TopoDS_Edge& e) {
    BRepAdaptor_Curve c(e);
    const double t = BRep_Tool::Parameter(v, e);
    gp_Pnt p;
    gp_Vec d;
    c.D1(t, p, d);
    return d;
  };
  const gp_Vec da = direction(a);
  const gp_Vec db = direction(b);
  if (da.Magnitude() < gp::Resolution() || db.Magnitude() < gp::Resolution()) {
    return false;
  }
  return da.IsParallel(db, angle);
}

// What join_edges did with the runs of two or more edges it found (the
// `geometry: whole faces:` trace, mitcad#4964): joined, or kept in their
// pieces because an edge is a seam or has no curve on a face, a curve is
// rational (concatenated joins no rational pieces), or the joined edge is
// not within its pieces' tolerance.
struct EdgeJoinCounts {
  int runs = 0;
  int joined = 0;
  int edges_joined = 0;
  int kept_seam = 0;
  int kept_rational = 0;
  int kept_tolerance = 0;
};

// (mitcad#5884) Which runs join_edges joins: through the vertices of
// `only_at` only where given, at tangents `angle` apart at most, of
// rational curves too where `rational_too`, and the joined edge with the
// lowest continuity its pieces had between the two faces where
// `keep_continuity`. The defaults are join_pieces' rules.
struct EdgeJoinRules {
  const ShapeMap* only_at = nullptr;
  double angle = 1.0e-6;
  bool rational_too = false;
  bool keep_continuity = false;
};

// The edges of `shape` along one curve between the same two faces, of which
// one is in `faces`, meeting tangentially at vertices of no other edge,
// joined into one edge. The history in `reshape`; what was done with the
// runs in `counts` where given; `rules` as EdgeJoinRules says.
TopoDS_Shape join_edges(const TopoDS_Shape& shape, const ShapeMap& faces, const occ::handle<BRepTools_ReShape>& reshape,
                        EdgeJoinCounts* counts = nullptr, const EdgeJoinRules& rules = EdgeJoinRules()) {
  EdgeJoinCounts unused;
  EdgeJoinCounts& count = counts != nullptr ? *counts : unused;
  AncestorMap edge_faces;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, edge_faces);
  AncestorMap vertex_edges;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_VERTEX, TopAbs_EDGE, vertex_edges);
  // The two faces of an edge, or none.
  const auto faces_of = [&](const TopoDS_Shape& edge) -> std::optional<std::pair<TopoDS_Shape, TopoDS_Shape>> {
    const NCollection_List<TopoDS_Shape>& around = edge_faces.FindFromKey(edge);
    if (around.Extent() != 2 || around.First().IsSame(around.Last())) {
      return std::nullopt;
    }
    return std::make_pair(around.First(), around.Last());
  };
  const auto same_faces = [&](const TopoDS_Shape& a, const TopoDS_Shape& b) {
    const auto fa = faces_of(a);
    const auto fb = faces_of(b);
    return fa && fb &&
           ((fa->first.IsSame(fb->first) && fa->second.IsSame(fb->second)) ||
            (fa->first.IsSame(fb->second) && fa->second.IsSame(fb->first))) &&
           (faces.Contains(fa->first) || faces.Contains(fa->second));
  };
  // The vertices a run of edges passes through.
  ShapeMap through;
  for (int k = 1; k <= vertex_edges.Extent(); ++k) {
    const NCollection_List<TopoDS_Shape>& around = vertex_edges.FindFromIndex(k);
    if (around.Extent() != 2) {
      continue;
    }
    const TopoDS_Edge a = TopoDS::Edge(around.First());
    const TopoDS_Edge b = TopoDS::Edge(around.Last());
    if (a.IsSame(b) || BRep_Tool::Degenerated(a) || BRep_Tool::Degenerated(b) || !same_faces(a, b)) {
      continue;
    }
    const TopoDS_Vertex v = TopoDS::Vertex(vertex_edges.FindKey(k));
    if (rules.only_at != nullptr && !rules.only_at->Contains(v)) {
      continue;
    }
    if (tangent_at(a, b, v, rules.angle)) {
      through.Add(v);
    }
  }
  if (through.IsEmpty()) {
    return shape;
  }
  ShapeMap done;
  BRep_Builder builder;
  for (int k = 1; k <= edge_faces.Extent(); ++k) {
    const TopoDS_Edge seed = TopoDS::Edge(edge_faces.FindKey(k));
    if (done.Contains(seed) || BRep_Tool::Degenerated(seed)) {
      continue;
    }
    TopoDS_Vertex v0, v1;
    TopExp::Vertices(seed, v0, v1);
    if (!through.Contains(v0) && !through.Contains(v1)) {
      continue;
    }
    // Back from the seed to the run's start, then forward along it: each
    // edge and whether the run goes along it.
    TopoDS_Edge start = seed;
    bool start_forward = true;
    {
      TopoDS_Vertex at = v0;
      TopoDS_Edge edge = seed;
      ShapeMap seen;
      seen.Add(seed);
      while (through.Contains(at)) {
        const NCollection_List<TopoDS_Shape>& around = vertex_edges.FindFromKey(at);
        const TopoDS_Edge next = TopoDS::Edge(around.First().IsSame(edge) ? around.Last() : around.First());
        if (seen.Contains(next)) {
          break;
        }
        seen.Add(next);
        TopoDS_Vertex n0, n1;
        TopExp::Vertices(next, n0, n1);
        // The run goes along `next` where it ends at `at`.
        start_forward = n1.IsSame(at);
        at = start_forward ? n0 : n1;
        edge = next;
        start = next;
      }
      if (start.IsSame(seed)) {
        start_forward = true;
      }
    }
    std::vector<std::pair<TopoDS_Edge, bool>> run;
    {
      TopoDS_Edge edge = start;
      bool forward = start_forward;
      ShapeMap seen;
      while (true) {
        seen.Add(edge);
        run.emplace_back(edge, forward);
        TopoDS_Vertex e0, e1;
        TopExp::Vertices(edge, e0, e1);
        const TopoDS_Vertex at = forward ? e1 : e0;
        if (!through.Contains(at)) {
          break;
        }
        const NCollection_List<TopoDS_Shape>& around = vertex_edges.FindFromKey(at);
        const TopoDS_Edge next = TopoDS::Edge(around.First().IsSame(edge) ? around.Last() : around.First());
        if (seen.Contains(next)) {
          break;
        }
        TopoDS_Vertex n0, n1;
        TopExp::Vertices(next, n0, n1);
        forward = n0.IsSame(at);
        edge = next;
      }
    }
    for (const auto& [edge, forward] : run) {
      done.Add(edge);
    }
    if (run.size() < 2) {
      continue;
    }
    ++count.runs;
    const auto pair = faces_of(run.front().first);
    const TopoDS_Face fa = TopoDS::Face(pair->first);
    const TopoDS_Face fb = TopoDS::Face(pair->second);
    // The curves joined along the run, in 3D and on both faces (none of
    // them a seam of its face).
    std::vector<occ::handle<Geom_BSplineCurve>> pieces3d;
    std::vector<occ::handle<Geom2d_BSplineCurve>> pieces_a, pieces_b;
    double tolerance = 0.0;
    bool ok = true;
    for (const auto& [edge, forward] : run) {
      if (BRep_Tool::IsClosed(edge, fa) || BRep_Tool::IsClosed(edge, fb)) {
        ok = false;
        break;
      }
      tolerance = std::max(tolerance, BRep_Tool::Tolerance(edge));
      double f = 0.0, l = 0.0;
      const occ::handle<Geom_Curve> c = BRep_Tool::Curve(edge, f, l);
      double fa0 = 0.0, la0 = 0.0, fb0 = 0.0, lb0 = 0.0;
      const occ::handle<Geom2d_Curve> ca = BRep_Tool::CurveOnSurface(edge, fa, fa0, la0);
      const occ::handle<Geom2d_Curve> cb = BRep_Tool::CurveOnSurface(edge, fb, fb0, lb0);
      if (c.IsNull() || ca.IsNull() || cb.IsNull()) {
        ok = false;
        break;
      }
      const occ::handle<Geom_BSplineCurve> s3 = spline_3d(c, f, l);
      const occ::handle<Geom2d_BSplineCurve> sa = spline_2d(ca, f, l);
      const occ::handle<Geom2d_BSplineCurve> sb = spline_2d(cb, f, l);
      // (Converted keeping the edge's parameter: an analytic curve's
      // conversion may change it.)
      const auto keeps = [&](double a, double b) {
        return std::abs(a - f) < Precision::PConfusion() && std::abs(b - l) < Precision::PConfusion();
      };
      if (!keeps(s3->FirstParameter(), s3->LastParameter()) || !keeps(sa->FirstParameter(), sa->LastParameter()) ||
          !keeps(sb->FirstParameter(), sb->LastParameter())) {
        ok = false;
        break;
      }
      if (!forward) {
        s3->Reverse();
        sa->Reverse();
        sb->Reverse();
      }
      pieces3d.push_back(s3);
      pieces_a.push_back(sa);
      pieces_b.push_back(sb);
    }
    if (!ok) {
      ++count.kept_seam;
      continue;
    }
    const std::vector<double> scales = speed_scales(pieces3d);
    const occ::handle<Geom_BSplineCurve> joined3d =
        concatenated<Geom_BSplineCurve, gp_Pnt>(pieces3d, scales, rules.rational_too);
    const occ::handle<Geom2d_BSplineCurve> joineda =
        concatenated<Geom2d_BSplineCurve, gp_Pnt2d>(pieces_a, scales, rules.rational_too);
    const occ::handle<Geom2d_BSplineCurve> joinedb =
        concatenated<Geom2d_BSplineCurve, gp_Pnt2d>(pieces_b, scales, rules.rational_too);
    if (joined3d.IsNull() || joineda.IsNull() || joinedb.IsNull()) {
      ++count.kept_rational;
      continue;
    }
    const double first = joined3d->FirstParameter();
    const double last = joined3d->LastParameter();
    TopoDS_Vertex a0, a1, b0, b1;
    TopExp::Vertices(run.front().first, a0, a1);
    TopExp::Vertices(run.back().first, b0, b1);
    const TopoDS_Vertex from = run.front().second ? a0 : a1;
    const TopoDS_Vertex to = run.back().second ? b1 : b0;
    TopoDS_Edge joined;
    builder.MakeEdge(joined, joined3d, tolerance);
    builder.Add(joined, from.Oriented(TopAbs_FORWARD));
    builder.Add(joined, to.Oriented(TopAbs_REVERSED));
    builder.UpdateEdge(joined, joineda, fa, tolerance);
    builder.UpdateEdge(joined, joinedb, fb, tolerance);
    builder.Range(joined, first, last);
    builder.SameParameter(joined, false);
    BRepLib::SameParameter(joined, tolerance);
    // (Kept in its pieces where their curves do not join into one edge
    // within their tolerance.)
    if (!BRep_Tool::SameParameter(joined) || BRep_Tool::Tolerance(joined) > std::max(10.0 * tolerance, 1.0e-5)) {
      ++count.kept_tolerance;
      continue;
    }
    if (rules.keep_continuity) {
      // (Tangent faces stay so along the joined edge: the geometry kernel's
      // corners take an edge of no stored continuity as sharp.)
      GeomAbs_Shape lowest = GeomAbs_CN;
      for (const auto& [edge, forward] : run) {
        lowest = std::min(lowest, BRep_Tool::Continuity(edge, fa, fb));
      }
      if (lowest != GeomAbs_C0) {
        builder.Continuity(joined, fa, fb, lowest);
      }
    }
    ++count.joined;
    count.edges_joined += static_cast<int>(run.size());
    reshape->Replace(run.front().first.Oriented(run.front().second ? TopAbs_FORWARD : TopAbs_REVERSED), joined);
    for (std::size_t i = 1; i < run.size(); ++i) {
      reshape->Remove(run[i].first);
    }
  }
  return reshape->Apply(shape);
}

} // namespace

// A joined face's surface for the `geometry: whole faces:` trace
// (mitcad#4964): its kind, its poles, and its inner knots of the degree's
// multiplicity along each direction (joints where it is not smooth, as
// where one_surface could not remove a joint's knot).
static std::string joined_surface_text(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Geom_BSplineSurface> s =
      occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(face, location));
  if (s.IsNull()) {
    return "not a B-spline";
  }
  const auto sharp = [](const NCollection_Array1<int>& multiplicities, int degree) {
    int n = 0;
    for (int i = multiplicities.Lower() + 1; i < multiplicities.Upper(); ++i) {
      n += multiplicities(i) >= degree ? 1 : 0;
    }
    return n;
  };
  char text[200];
  std::snprintf(text, sizeof text, "%s B-spline, degrees %d/%d, poles %dx%d, knots %dx%d, %d/%d joints not smooth",
                s->IsURational() || s->IsVRational() ? "rational" : "polynomial", s->UDegree(), s->VDegree(),
                s->NbUPoles(), s->NbVPoles(), s->NbUKnots(), s->NbVKnots(),
                sharp(s->UMultiplicities(), s->UDegree()), sharp(s->VMultiplicities(), s->VDegree()));
  return text;
}

// A face's first name for the trace.
static std::string piece_name(const Shape& body, int f) {
  const NameList& names = body.face_names(f);
  return names.empty() ? std::string("(no name)") : names.front();
}

// Seconds since `start` (the trace).
static double seconds_from(std::chrono::steady_clock::time_point start) {
  return std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
}

// join_surface_pieces on a body of its own (its edges get the joined faces'
// curves in place).
// Whether OCCT's checker finds the faces of `faces` valid but for whether
// each outline crosses itself (join_surface_pieces' `pieces_checked`,
// mitcad#5395). The checker without its geometric controls checks the
// vertices, the edges' ranges and representations, each outline's closure
// in space and on its face and its orientation, and how the outlines lie
// in each other; of its geometric controls the edges' (each curve on a
// face against the edge's curve in space) are run here, edge by edge on
// each face. The one left out is BRepCheck_Wire::SelfIntersect, which runs
// only with the geometric controls.
static bool valid_but_outline_crossings(const TopoDS_Shape& faces) {
  if (!BRepCheck_Analyzer(faces, false).IsValid()) {
    return false;
  }
  const auto clean = [](const NCollection_List<BRepCheck_Status>& statuses) {
    for (NCollection_List<BRepCheck_Status>::Iterator it(statuses); it.More(); it.Next()) {
      if (it.Value() != BRepCheck_NoError) {
        return false;
      }
    }
    return true;
  };
  for (TopExp_Explorer f(faces, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    ShapeMap seen;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      if (seen.Contains(e.Current())) {
        continue;
      }
      seen.Add(e.Current());
      try {
        OCC_CATCH_SIGNALS
        const occ::handle<BRepCheck_Edge> check = new BRepCheck_Edge(TopoDS::Edge(e.Current()));
        check->InContext(face);
        if (!clean(check->Status()) || !check->IsStatusOnShape(face) || !clean(check->StatusOnShape(face))) {
          return false;
        }
      } catch (const Standard_Failure&) {
        return false;
      }
    }
  }
  return true;
}

static ShapePtr join_pieces(const Shape& body, const std::vector<int>& faces, bool rational, bool pieces_checked,
                            const std::vector<std::pair<int, int>>& apart) {
  const auto start = std::chrono::steady_clock::now();
  // The faces by their surfaces, in groups connected through their edges.
  std::vector<std::vector<int>> groups;
  {
    std::vector<int> left = faces;
    AncestorMap edge_faces;
    TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
    while (!left.empty()) {
      const int root = left.back();
      left.pop_back();
      std::vector<int> group{root};
      for (std::size_t g = 0; g < group.size(); ++g) {
        // (Across an edge, the next piece of the surface: pieces of one
        // B-spline surface overlap only where they meet.)
        TopLoc_Location lg;
        const occ::handle<Geom_Surface> sg = BRep_Tool::Surface(body.face(group[g]), lg);
        for (TopExp_Explorer e(body.face(group[g]), TopAbs_EDGE); e.More(); e.Next()) {
          for (const TopoDS_Shape& neighbour : edge_faces.FindFromKey(e.Current())) {
            const int n = body.face_index(neighbour);
            const auto it = std::find(left.begin(), left.end(), n);
            if (it == left.end() || std::any_of(apart.begin(), apart.end(), [&](const std::pair<int, int>& pair) {
                  return pair == std::make_pair(group[g], n) || pair == std::make_pair(n, group[g]);
                })) {
              continue;
            }
            TopLoc_Location ln;
            const occ::handle<Geom_Surface> sn = BRep_Tool::Surface(TopoDS::Face(neighbour), ln);
            if (same_surface(sn, sg, rational) && ln.IsEqual(lg) &&
                neighbour.Orientation() == body.face(root).Orientation()) {
              group.push_back(n);
              left.erase(it);
            }
          }
        }
      }
      if (group.size() > 1) {
        groups.push_back(group);
      }
    }
  }
  if (groups.empty()) {
    return std::make_shared<Shape>(body);
  }
  const bool trace = import_trace_on();
  const double grouped = trace ? seconds_from(start) : 0.0;
  const auto faces_start = std::chrono::steady_clock::now();
  // The groups joined, each into the first piece's place.
  occ::handle<BRepTools_ReShape> faces_reshape = new BRepTools_ReShape();
  std::vector<std::pair<TopoDS_Face, NameList>> joined_faces;
  std::size_t joined_pieces = 0;
  for (const std::vector<int>& group : groups) {
    std::vector<TopoDS_Face> pieces;
    for (const int i : group) {
      pieces.push_back(TopoDS::Face(body.face(i).Oriented(TopAbs_FORWARD)));
    }
    TopoDS_Face joined = join_faces(pieces);
    if (joined.IsNull()) {
      if (trace) {
        std::fprintf(stderr, "geometry: whole faces: %zu pieces of %s not joined: their surfaces or loops do not join\n",
                     group.size(), piece_name(body, group.front()).c_str());
      }
      return nullptr;
    }
    joined_pieces += group.size();
    if (trace) {
      std::fprintf(stderr, "geometry: whole faces: %zu pieces of %s into one face on a %s\n", group.size(),
                   piece_name(body, group.front()).c_str(), joined_surface_text(joined).c_str());
    }
    joined.Orientation(body.face(group.front()).Orientation());
    NameList names;
    for (const int i : group) {
      const NameList& own = body.face_names(i);
      names.insert(names.end(), own.begin(), own.end());
    }
    faces_reshape->Replace(body.face(group.front()), joined);
    for (std::size_t k = 1; k < group.size(); ++k) {
      faces_reshape->Remove(body.face(group[k]));
    }
    joined_faces.emplace_back(joined, names);
  }
  const TopoDS_Shape with_faces = faces_reshape->Apply(body.occt());
  // The names: the others' carried, the joined faces' their pieces'.
  std::vector<int> pieces_of_groups;
  for (const std::vector<int>& group : groups) {
    pieces_of_groups.insert(pieces_of_groups.end(), group.begin(), group.end());
  }
  FaceNamer face_namer(with_faces);
  face_namer.carry(*faces_reshape->History(), body, pieces_of_groups);
  for (const auto& [face, names] : joined_faces) {
    for (const std::string& name : names) {
      face_namer.add(face, name);
    }
  }
  const ShapePtr step = face_namer.shape();
  const double faces_time = trace ? seconds_from(faces_start) : 0.0;
  const auto edges_start = std::chrono::steady_clock::now();
  // The joined faces' edges along one curve joined.
  ShapeMap joined_set;
  for (const auto& [face, names] : joined_faces) {
    joined_set.Add(face);
  }
  occ::handle<BRepTools_ReShape> edges_reshape = new BRepTools_ReShape();
  EdgeJoinCounts edge_counts;
  const TopoDS_Shape result = join_edges(step->occt(), joined_set, edges_reshape, &edge_counts);
  FaceNamer namer(result);
  namer.carry(*edges_reshape->History(), *step);
  const double edges_time = trace ? seconds_from(edges_start) : 0.0;
  const auto check_start = std::chrono::steady_clock::now();
  // (The faces that changed checked: the others are the body's.)
  ShapeMap before;
  TopExp::MapShapes(body.occt(), TopAbs_FACE, before);
  BRep_Builder builder;
  TopoDS_Compound changed;
  builder.MakeCompound(changed);
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    if (!before.Contains(f.Current())) {
      builder.Add(changed, f.Current());
    }
  }
  // (Pieces found valid: their outlines not crossed with each other again,
  // valid_but_outline_crossings, mitcad#5395.)
  const bool valid = pieces_checked ? valid_but_outline_crossings(changed) : BRepCheck_Analyzer(changed).IsValid();
  if (trace) {
    std::fprintf(stderr,
                 "geometry: whole faces: %zu pieces into %zu faces%s in %.3f s (grouped %.3f s, faces %.3f s); "
                 "edges: %d runs, %d joined of %d edges, kept %d rational, %d past their tolerance, %d on a seam "
                 "or without curves, in %.3f s; checked in %.3f s%s: %s\n",
                 joined_pieces, joined_faces.size(), rational ? " (rational pieces too)" : "", seconds_from(start),
                 grouped, faces_time, edge_counts.runs, edge_counts.joined, edge_counts.edges_joined,
                 edge_counts.kept_rational, edge_counts.kept_tolerance, edge_counts.kept_seam, edges_time,
                 seconds_from(check_start), pieces_checked ? " (the pieces checked before, outlines not crossed)" : "",
                 valid ? "valid" : "not valid, the pieces kept");
  }
  if (!valid) {
    return nullptr;
  }
  return namer.shape();
}

// Whether two surfaces are one: the same, copies of one (a cylinder of the
// same frame and radius), or pieces of one B-spline surface (the same along
// u, along v of ranges that meet or overlap, and the same where they do),
// so that a curve on the one is the same curve on the other.
bool same_surface(const occ::handle<Geom_Surface>& a, const occ::handle<Geom_Surface>& b, bool rational) {
  if (a == b) {
    return true;
  }
  constexpr double kSame = 1.0e-9;
  const auto ca = occ::down_cast<Geom_CylindricalSurface>(a);
  const auto cb = occ::down_cast<Geom_CylindricalSurface>(b);
  if (!ca.IsNull() && !cb.IsNull()) {
    const gp_Ax3 fa = ca->Position();
    const gp_Ax3 fb = cb->Position();
    return std::abs(ca->Radius() - cb->Radius()) < kSame && fa.Location().Distance(fb.Location()) < kSame &&
           fa.Direction().IsEqual(fb.Direction(), kSame) && fa.XDirection().IsEqual(fb.XDirection(), kSame) &&
           fa.Direct() == fb.Direct();
  }
  const auto sa = occ::down_cast<Geom_BSplineSurface>(a);
  const auto sb = occ::down_cast<Geom_BSplineSurface>(b);
  // Copies of one periodic B-spline surface: the faces of a loft's side
  // round the whole section with Tangent Edges Keep, each on a copy of its
  // chain's periodic surface (loft_skin.cpp, mitcad#2300). Pieces of such a
  // surface are only taken as one where they are copies of it.
  if (!sa.IsNull() && !sb.IsNull() &&
      (sa->IsUPeriodic() || sa->IsVPeriodic() || sb->IsUPeriodic() || sb->IsVPeriodic())) {
    if (sa->IsUPeriodic() != sb->IsUPeriodic() || sa->IsVPeriodic() != sb->IsVPeriodic() ||
        sa->UDegree() != sb->UDegree() || sa->VDegree() != sb->VDegree() || sa->NbUPoles() != sb->NbUPoles() ||
        sa->NbVPoles() != sb->NbVPoles() || sa->NbUKnots() != sb->NbUKnots() ||
        sa->NbVKnots() != sb->NbVKnots() || sa->IsURational() != sb->IsURational() ||
        sa->IsVRational() != sb->IsVRational()) {
      return false;
    }
    for (int i = 1; i <= sa->NbUKnots(); ++i) {
      if (std::abs(sa->UKnot(i) - sb->UKnot(i)) > kSame || sa->UMultiplicity(i) != sb->UMultiplicity(i)) {
        return false;
      }
    }
    for (int i = 1; i <= sa->NbVKnots(); ++i) {
      if (std::abs(sa->VKnot(i) - sb->VKnot(i)) > kSame || sa->VMultiplicity(i) != sb->VMultiplicity(i)) {
        return false;
      }
    }
    for (int i = 1; i <= sa->NbUPoles(); ++i) {
      for (int j = 1; j <= sa->NbVPoles(); ++j) {
        if (sa->Pole(i, j).Distance(sb->Pole(i, j)) > kSame || std::abs(sa->Weight(i, j) - sb->Weight(i, j)) > kSame) {
          return false;
        }
      }
    }
    return true;
  }
  // (Rational ones only with `rational`, their values compared as the
  // others': a rounded thread's arcs screwed along the helix, which a
  // thread joins only with ThreadOptions::join_arcs. Joined, both rounded
  // threads of a design fell back, mitcad#4833: not by the join's time,
  // mitcad#4964, but because the measure left out the helix's knots,
  // mitcad#5398; with that fixed, a later offset of the body carrying them
  // took past the item's time, until OCCT port patch 5517 searched a
  // crease's corner near its vertex first; since then the thread joins
  // them by default, mitcad#5517.)
  if (sa.IsNull() || sb.IsNull() || sa->UDegree() != sb->UDegree() || sa->VDegree() != sb->VDegree() ||
      sa->NbUPoles() != sb->NbUPoles() || sa->NbUKnots() != sb->NbUKnots() ||
      sa->IsURational() != sb->IsURational() || sa->IsVRational() != sb->IsVRational() ||
      (!rational && (sa->IsURational() || sa->IsVRational())) || sa->IsUPeriodic() || sa->IsVPeriodic() ||
      sb->IsUPeriodic() || sb->IsVPeriodic()) {
    return false;
  }
  for (int i = 1; i <= sa->NbUKnots(); ++i) {
    if (std::abs(sa->UKnot(i) - sb->UKnot(i)) > kSame || sa->UMultiplicity(i) != sb->UMultiplicity(i)) {
      return false;
    }
  }
  double au0 = 0, au1 = 0, av0 = 0, av1 = 0, bu0 = 0, bu1 = 0, bv0 = 0, bv1 = 0;
  sa->Bounds(au0, au1, av0, av1);
  sb->Bounds(bu0, bu1, bv0, bv1);
  const double low = std::max(av0, bv0);
  const double high = std::min(av1, bv1);
  if (high < low - kSame) {
    return false;
  }
  for (const double fv : {0.0, 0.5, 1.0}) {
    for (const double fu : {0.0, 0.5, 1.0}) {
      const double u = au0 + fu * (au1 - au0);
      const double v = low + fv * (std::max(high, low) - low);
      if (sa->Value(u, v).Distance(sb->Value(u, v)) > kSame) {
        return false;
      }
    }
  }
  return true;
}

// The one surface of pieces on one surface (same_surface): the surface
// itself, or the pieces of a B-spline surface joined along v, each cut in
// the middle of its overlap with the next, of the same parameters (knots of
// their joints removed where the surface is as smooth there as on either
// side). Null where they do not join.
occ::handle<Geom_Surface> one_surface(const std::vector<occ::handle<Geom_Surface>>& pieces) {
  bool all_one = true;
  for (const occ::handle<Geom_Surface>& s : pieces) {
    all_one = all_one && s == pieces.front();
  }
  if (all_one || occ::down_cast<Geom_BSplineSurface>(pieces.front()).IsNull()) {
    return pieces.front();
  }
  std::vector<occ::handle<Geom_BSplineSurface>> splines;
  for (const occ::handle<Geom_Surface>& s : pieces) {
    const auto spline = occ::down_cast<Geom_BSplineSurface>(s);
    if (spline.IsNull()) {
      return nullptr;
    }
    bool seen = false;
    for (const auto& known : splines) {
      seen = seen || known == spline;
    }
    if (!seen) {
      splines.push_back(spline);
    }
  }
  const auto v_first = [](const occ::handle<Geom_BSplineSurface>& s) {
    double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
    s->Bounds(u0, u1, v0, v1);
    return v0;
  };
  std::sort(splines.begin(), splines.end(),
            [&](const auto& x, const auto& y) { return v_first(x) < v_first(y); });
  occ::handle<Geom_BSplineSurface> joined = occ::down_cast<Geom_BSplineSurface>(splines.front()->Copy());
  for (std::size_t k = 1; k < splines.size(); ++k) {
    double u0 = 0, u1 = 0, v0 = 0, v1 = 0, w0 = 0, w1 = 0, x0 = 0, x1 = 0;
    joined->Bounds(u0, u1, v0, v1);
    occ::handle<Geom_BSplineSurface> next = occ::down_cast<Geom_BSplineSurface>(splines[k]->Copy());
    next->Bounds(w0, w1, x0, x1);
    if (x1 <= v1) {
      continue;
    }
    if (x0 > v1 + 1.0e-9) {
      return nullptr;
    }
    const double cut = 0.5 * (std::max(x0, v0) + v1);
    joined->Segment(u0, u1, v0, cut);
    next->Segment(u0, u1, cut, x1);
    const int degree = joined->VDegree();
    if (next->VDegree() != degree) {
      return nullptr;
    }
    const int nu = joined->NbUPoles();
    const int na = joined->NbVPoles();
    const int nb = next->NbVPoles();
    // A rational surface's weights go with its poles (mitcad#4833); the
    // next piece's are scaled to meet the joined one's at the joint (one
    // factor over the whole piece leaves its surface as it was), and pieces
    // whose weights there do not differ by one factor do not join.
    const bool rational = joined->IsURational() || joined->IsVRational();
    if (rational != (next->IsURational() || next->IsVRational())) {
      return nullptr;
    }
    double factor = 1.0;
    if (rational) {
      factor = joined->Weight(1, na) / next->Weight(1, 1);
      for (int i = 1; i <= nu; ++i) {
        if (std::abs(next->Weight(i, 1) * factor - joined->Weight(i, na)) > 1.0e-9 * joined->Weight(i, na)) {
          return nullptr;
        }
      }
    }
    NCollection_Array2<gp_Pnt> poles(1, nu, 1, na + nb - 1);
    NCollection_Array2<double> weights(1, nu, 1, na + nb - 1);
    for (int i = 1; i <= nu; ++i) {
      for (int j = 1; j <= na; ++j) {
        poles.SetValue(i, j, joined->Pole(i, j));
        weights.SetValue(i, j, joined->Weight(i, j));
      }
      for (int j = 2; j <= nb; ++j) {
        poles.SetValue(i, na + j - 1, next->Pole(i, j));
        weights.SetValue(i, na + j - 1, next->Weight(i, j) * factor);
      }
    }
    const int ka = joined->NbVKnots();
    const int kb = next->NbVKnots();
    NCollection_Array1<double> vknots(1, ka + kb - 1);
    NCollection_Array1<int> vmults(1, ka + kb - 1);
    for (int i = 1; i <= ka; ++i) {
      vknots.SetValue(i, joined->VKnot(i));
      vmults.SetValue(i, joined->VMultiplicity(i));
    }
    vmults.SetValue(ka, degree);
    for (int i = 2; i <= kb; ++i) {
      vknots.SetValue(ka + i - 1, next->VKnot(i));
      vmults.SetValue(ka + i - 1, next->VMultiplicity(i));
    }
    const NCollection_Array1<double> uknots = joined->UKnots();
    const NCollection_Array1<int> umults = joined->UMultiplicities();
    joined = rational ? new Geom_BSplineSurface(poles, weights, uknots, vknots, umults, vmults, joined->UDegree(),
                                                degree)
                      : new Geom_BSplineSurface(poles, uknots, vknots, umults, vmults, joined->UDegree(), degree);
    // (The joint as smooth as the surface it was cut from where it can be.)
    for (int m = 0; m < degree && !joined->RemoveVKnot(ka, m, 1.0e-9); ++m) {
    }
  }
  return joined;
}

ShapePtr join_surface_pieces(const Shape& body, const std::vector<int>& faces, bool rational, bool pieces_checked,
                             const std::vector<std::pair<int, int>>& apart) {
  if (faces.size() < 2) {
    return std::make_shared<Shape>(body);
  }
  // (On a copy: the joined faces' edges get their curves on the joined
  // faces in place, and the body's pieces keep theirs.)
  const InputCopy copy(body.occt());
  FaceNamer namer(copy.shape());
  for (int i = 0; i < body.face_count(); ++i) {
    for (const std::string& name : body.face_names(i)) {
      namer.add(copy.of(body.face(i)), name);
    }
  }
  const ShapePtr own = namer.shape();
  const auto image = [&](int f) { return own->face_index(copy.of(body.face(f))); };
  std::vector<int> mapped;
  for (const int f : faces) {
    mapped.push_back(image(f));
  }
  std::vector<std::pair<int, int>> mapped_apart;
  for (const auto& [a, b] : apart) {
    mapped_apart.emplace_back(image(a), image(b));
  }
  return join_pieces(*own, mapped, rational, pieces_checked, mapped_apart);
}

namespace {

double distance_to(const gp_Pnt& point, const TopoDS_Shape& shape) {
  BRepExtrema_DistShapeShape extrema(BRepBuilderAPI_MakeVertex(point).Vertex(), shape);
  return extrema.IsDone() && extrema.NbSolution() > 0 ? extrema.Value() : RealLast();
}

// The face on its own piece of its B-spline surface, over its parameters
// and a little more (of the same parameters, so its edges' curves on it
// stay): a piece of a face of many turns, on a surface of many turns, which
// later booleans near it take far longer on. Other faces as they are.
TopoDS_Face on_own_piece(const TopoDS_Face& face) {
  TopLoc_Location location;
  const auto spline = occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(face, location));
  if (spline.IsNull() || spline->IsUPeriodic() || spline->IsVPeriodic()) {
    return face;
  }
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  double a0 = 0.0, a1 = 0.0, b0 = 0.0, b1 = 0.0;
  spline->Bounds(a0, a1, b0, b1);
  const double f0 = std::max(a0, u0 - 0.05 * (u1 - u0));
  const double f1 = std::min(a1, u1 + 0.05 * (u1 - u0));
  const double g0 = std::max(b0, v0 - 0.05 * (v1 - v0));
  const double g1 = std::min(b1, v1 + 0.05 * (v1 - v0));
  if ((f1 - f0) > 0.5 * (a1 - a0) && (g1 - g0) > 0.5 * (b1 - b0)) {
    return face;
  }
  const occ::handle<Geom_BSplineSurface> own = occ::down_cast<Geom_BSplineSurface>(spline->Copy());
  own->Segment(f0, f1, g0, g1);
  BRep_Builder builder;
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  TopoDS_Face result;
  builder.MakeFace(result, own, location, BRep_Tool::Tolerance(face));
  for (TopExp_Explorer x(forward, TopAbs_EDGE); x.More(); x.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
    const double tolerance = BRep_Tool::Tolerance(edge);
    double a = 0.0, b = 0.0;
    if (BRep_Tool::IsClosed(edge, forward)) {
      const occ::handle<Geom2d_Curve> c1 =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Oriented(TopAbs_FORWARD)), forward, a, b);
      const occ::handle<Geom2d_Curve> c2 =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Oriented(TopAbs_REVERSED)), forward, a, b);
      builder.UpdateEdge(edge, c1, c2, result, tolerance);
    } else {
      builder.UpdateEdge(edge, BRep_Tool::CurveOnSurface(edge, forward, a, b), result, tolerance);
    }
    builder.Range(edge, result, a, b);
  }
  for (TopoDS_Iterator w(forward); w.More(); w.Next()) {
    builder.Add(result, w.Value());
  }
  result.Orientation(face.Orientation());
  return result;
}

// The cuts of faces of a shape along curves on them: the vertices where
// the cuts cross the faces' edges (an edge's own vertex where they cross it
// there) and each face's cuts as wires of one edge between two of them.
class Cuts {
public:
  using Pieces = std::pair<TopoDS_Face, NCollection_List<TopoDS_Shape>>;

  // Cuts `face` along the parts inside it of a curve on it (`curve` in 3D,
  // `pcurve` on the face's surface, of one parameter, from `first` to
  // `last`) that run from one of its edges to another.
  void add(const TopoDS_Face& face, const occ::handle<Geom_Curve>& curve, const occ::handle<Geom2d_Curve>& pcurve,
           double first, double last) {
    struct Crossing {
      double at;
      TopoDS_Edge side;
      double on_side;
    };
    std::vector<Crossing> crossings;
    const occ::handle<Geom2d_Curve> cut = new Geom2d_TrimmedCurve(pcurve, first, last);
    for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge& side = TopoDS::Edge(x.Current());
      double a = 0.0, b = 0.0;
      const occ::handle<Geom2d_Curve> on_face = BRep_Tool::CurveOnSurface(side, face, a, b);
      if (on_face.IsNull() || b - a < Precision::PConfusion()) {
        continue;
      }
      Geom2dAPI_InterCurveCurve crossing(cut, new Geom2d_TrimmedCurve(on_face, a, b), 1.0e-9);
      for (int i = 1; i <= crossing.NbPoints(); ++i) {
        const IntRes2d_IntersectionPoint& point = crossing.Intersector().Point(i);
        crossings.push_back(Crossing{point.ParamOnFirst(), side, point.ParamOnSecond()});
      }
    }
    std::sort(crossings.begin(), crossings.end(), [](const Crossing& x, const Crossing& y) { return x.at < y.at; });
    const double tolerance = BRep_Tool::Tolerance(face);
    const double same = 1.0e-7 * std::max(1.0, last - first);
    for (std::size_t i = 0; i + 1 < crossings.size(); ++i) {
      const Crossing& from = crossings[i];
      const Crossing& to = crossings[i + 1];
      if (to.at - from.at < same) {
        continue;
      }
      BRepClass_FaceClassifier classifier(face, pcurve->Value(0.5 * (from.at + to.at)), tolerance);
      if (classifier.State() != TopAbs_IN) {
        continue;
      }
      const TopoDS_Vertex start = vertex_on(from.side, from.on_side);
      const TopoDS_Vertex end = vertex_on(to.side, to.on_side);
      if (start.IsSame(end)) {
        continue;
      }
      // (Its ends at the vertices, within the gap between them and the
      // curve.)
      const double gap = std::max(curve->Value(from.at).Distance(BRep_Tool::Pnt(start)),
                                  curve->Value(to.at).Distance(BRep_Tool::Pnt(end)));
      const double within = std::max(tolerance, 1.5 * gap);
      BRep_Builder builder;
      TopoDS_Edge edge;
      builder.MakeEdge(edge, curve, within);
      builder.Add(edge, start.Oriented(TopAbs_FORWARD));
      builder.Add(edge, end.Oriented(TopAbs_REVERSED));
      builder.Range(edge, from.at, to.at);
      builder.UpdateEdge(edge, pcurve, face, within);
      builder.Range(edge, face, from.at, to.at);
      BRepLib::SameParameter(edge, tolerance);
      m_wires[face].push_back(BRepBuilderAPI_MakeWire(edge).Wire());
      m_ends.emplace_back(from.side, from.on_side);
      m_ends.emplace_back(to.side, to.on_side);
    }
  }

  // Where the cuts so far end: on which edge, at which parameter.
  const std::vector<std::pair<TopoDS_Edge, double>>& ends() const { return m_ends; }

  bool empty() const { return m_wires.empty(); }

  // `shape` split along the cuts: the edges they cross split at their
  // vertices, the faces they cut built anew from their edges and the cuts
  // (both ways), each face's pieces in `pieces`. Null where a face cannot
  // be split.
  TopoDS_Shape apply(const TopoDS_Shape& shape, std::vector<Pieces>& pieces,
                     const occ::handle<BRepTools_ReShape>& reshape) const {
    BRep_Builder builder;
    std::map<const TopoDS_TShape*, std::vector<TopoDS_Edge>> edge_pieces;
    {
      std::map<const TopoDS_TShape*, std::vector<std::pair<double, TopoDS_Vertex>>> on_edges;
      std::map<const TopoDS_TShape*, TopoDS_Edge> edges;
      for (const auto& [vertex, at, edge] : m_vertices) {
        on_edges[edge.TShape().get()].emplace_back(at, vertex);
        edges[edge.TShape().get()] = TopoDS::Edge(edge.Oriented(TopAbs_FORWARD));
      }
      for (auto& [key, points] : on_edges) {
        const TopoDS_Edge& edge = edges[key];
        TopoDS_Vertex v0, v1;
        TopExp::Vertices(edge, v0, v1);
        double a = 0.0, b = 0.0;
        BRep_Tool::Range(edge, a, b);
        std::sort(points.begin(), points.end(), [](const auto& x, const auto& y) { return x.first < y.first; });
        points.insert(points.begin(), {a, v0});
        points.emplace_back(b, v1);
        TopoDS_Compound parts;
        builder.MakeCompound(parts);
        for (std::size_t i = 0; i + 1 < points.size(); ++i) {
          TopoDS_Edge part = TopoDS::Edge(edge.EmptyCopied());
          part.Orientation(TopAbs_FORWARD);
          builder.Add(part, points[i].second.Oriented(TopAbs_FORWARD));
          builder.Add(part, points[i + 1].second.Oriented(TopAbs_REVERSED));
          builder.Range(part, points[i].first, points[i + 1].first);
          for (std::size_t j : {i, i + 1}) {
            builder.UpdateVertex(points[j].second, points[j].first, part, BRep_Tool::Tolerance(points[j].second));
          }
          edge_pieces[key].push_back(part);
          builder.Add(parts, part);
        }
        reshape->Replace(edge, parts);
      }
    }
    for (const auto& [face, wires] : m_wires) {
      const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
      NCollection_List<TopoDS_Shape> edges;
      for (TopExp_Explorer x(forward, TopAbs_EDGE); x.More(); x.Next()) {
        const auto found = edge_pieces.find(x.Current().TShape().get());
        if (found == edge_pieces.end()) {
          edges.Append(x.Current());
          continue;
        }
        for (const TopoDS_Edge& part : found->second) {
          edges.Append(part.Oriented(x.Current().Orientation()));
        }
      }
      for (const TopoDS_Wire& wire : wires) {
        for (TopExp_Explorer x(wire, TopAbs_EDGE); x.More(); x.Next()) {
          edges.Append(x.Current().Oriented(TopAbs_FORWARD));
          edges.Append(x.Current().Oriented(TopAbs_REVERSED));
        }
      }
      BOPAlgo_BuilderFace build;
      build.SetFace(forward);
      build.SetShapes(edges);
      build.Perform();
      if (build.HasErrors() || build.Areas().Extent() < 2) {
        return TopoDS_Shape();
      }
      TopoDS_Compound areas;
      builder.MakeCompound(areas);
      NCollection_List<TopoDS_Shape> faces;
      for (const TopoDS_Shape& area : build.Areas()) {
        faces.Append(on_own_piece(TopoDS::Face(area)));
        builder.Add(areas, faces.Last());
      }
      reshape->Replace(forward, areas);
      NCollection_List<TopoDS_Shape> own;
      for (const TopoDS_Shape& area : faces) {
        own.Append(area.Oriented(face.Orientation() == TopAbs_REVERSED ? TopAbs::Reverse(area.Orientation())
                                                                        : area.Orientation()));
      }
      pieces.emplace_back(face, own);
    }
    return reshape->Apply(shape);
  }

private:
  // The vertex at a parameter of an edge: its own at its ends, else one
  // added on it (once for each point).
  TopoDS_Vertex vertex_on(const TopoDS_Edge& side, double at) {
    TopoDS_Vertex v0, v1;
    TopExp::Vertices(side, v0, v1);
    double a = 0.0, b = 0.0;
    BRep_Tool::Range(side, a, b);
    const double same = 1.0e-7 * std::max(1.0, b - a);
    if (std::abs(at - a) < same && !v0.IsNull()) {
      return v0;
    }
    if (std::abs(at - b) < same && !v1.IsNull()) {
      return v1;
    }
    for (const auto& [vertex, known, edge] : m_vertices) {
      if (edge.IsSame(side) && std::abs(known - at) < same) {
        return vertex;
      }
    }
    BRepAdaptor_Curve curve(side);
    TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(curve.Value(at)).Vertex();
    BRep_Builder().UpdateVertex(vertex, std::max(BRep_Tool::Tolerance(side), Precision::Confusion()));
    m_vertices.emplace_back(vertex, at, side);
    return vertex;
  }

  std::vector<std::tuple<TopoDS_Vertex, double, TopoDS_Edge>> m_vertices;
  std::vector<std::pair<TopoDS_Edge, double>> m_ends;
  std::map<TopoDS_Face, std::vector<TopoDS_Wire>, std::function<bool(const TopoDS_Face&, const TopoDS_Face&)>> m_wires{
      [](const TopoDS_Face& x, const TopoDS_Face& y) { return x.TShape().get() < y.TShape().get(); }};
};

} // namespace

ShapePtr split_joined_pieces(const Shape& result, const Shape& body, const std::vector<int>& faces,
                             const std::string& feature, const std::string& role, double reach) {
  constexpr double kOn = 1.0e-4;
  std::vector<char> joined(static_cast<std::size_t>(body.face_count()), 0);
  std::set<std::string> piece_names;
  for (const int f : faces) {
    joined[static_cast<std::size_t>(f)] = 1;
    piece_names.insert(body.face_names(f).begin(), body.face_names(f).end());
  }
  // The edges where the pieces met (between two pieces on one surface),
  // and the pieces' other edges (along which roundings run).
  std::vector<int> between;
  std::vector<int> along;
  AncestorMap edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  for (int e = 0; e < body.edge_count(); ++e) {
    if (!edge_faces.Contains(body.edge(e))) {
      continue;
    }
    std::vector<int> sides;
    for (const TopoDS_Shape& face : edge_faces.FindFromKey(body.edge(e))) {
      sides.push_back(body.face_index(face));
    }
    const auto is_piece = [&](int f) { return f >= 0 && joined[static_cast<std::size_t>(f)] != 0; };
    const bool met = sides.size() == 2 && is_piece(sides[0]) && is_piece(sides[1]) && [&] {
      TopLoc_Location la, lb;
      const occ::handle<Geom_Surface> sa = BRep_Tool::Surface(body.face(sides[0]), la);
      const occ::handle<Geom_Surface> sb = BRep_Tool::Surface(body.face(sides[1]), lb);
      return la.IsEqual(lb) && same_surface(sa, sb);
    }();
    if (met) {
      between.push_back(e);
    } else if (std::any_of(sides.begin(), sides.end(), is_piece)) {
      along.push_back(e);
    }
  }
  if (between.empty()) {
    return std::make_shared<Shape>(result);
  }
  // The cuts: over each face on the joined pieces, the edges where its
  // pieces met; across each face generated along the pieces' edges, where
  // two of those edges met, the iso-line of its surface through that point
  // (the rounding's section there). Each as its parts inside the face.
  const std::string generated = face_name(feature, role) + "(";
  Cuts cuts;
  for (const int e : between) {
    const TopoDS_Edge& edge = body.edge(e);
    const TopoDS_Face& piece = TopoDS::Face(edge_faces.FindFromKey(edge).First());
    const NameList& own = body.face_names(body.face_index(piece));
    double first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    const occ::handle<Geom2d_Curve> on_piece = BRep_Tool::CurveOnSurface(edge, piece, first, last);
    if (curve.IsNull() || on_piece.IsNull()) {
      continue;
    }
    for (int f = 0; f < result.face_count(); ++f) {
      const NameList& names = result.face_names(f);
      if (std::none_of(own.begin(), own.end(), [&](const std::string& n) {
            return std::find(names.begin(), names.end(), n) != names.end();
          })) {
        continue;
      }
      // (The joined face's surface has the pieces' parameters; on a
      // periodic one, the edge in the period the face holds it in.)
      const TopoDS_Face& face = result.face(f);
      occ::handle<Geom2d_Curve> pcurve = on_piece;
      const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
      if (surface->IsUPeriodic()) {
        double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
        BRepTools::UVBounds(face, u0, u1, v0, v1);
        const double period = surface->UPeriod();
        const gp_Pnt2d middle = on_piece->Value(0.5 * (first + last));
        for (int k = static_cast<int>(std::floor((u0 - middle.X()) / period)) - 1;
             middle.X() + k * period <= u1 + period; ++k) {
          const gp_Pnt2d moved(middle.X() + k * period, middle.Y());
          if (BRepClass_FaceClassifier(face, moved, BRep_Tool::Tolerance(face)).State() == TopAbs_IN) {
            pcurve = occ::down_cast<Geom2d_Curve>(on_piece->Translated(gp_Vec2d(k * period, 0.0)));
            break;
          }
        }
      }
      cuts.add(face, curve, pcurve, first, last);
    }
  }
  // Across the generated faces, from where those cuts end on their edges.
  AncestorMap result_edge_faces;
  TopExp::MapShapesAndUniqueAncestors(result.occt(), TopAbs_EDGE, TopAbs_FACE, result_edge_faces);
  const std::vector<std::pair<TopoDS_Edge, double>> ends = cuts.ends();
  for (const auto& [side, at] : ends) {
    if (!result_edge_faces.Contains(side)) {
      continue;
    }
    for (const TopoDS_Shape& next : result_edge_faces.FindFromKey(side)) {
      const NameList& names = result.names_of_face(next);
      if (std::none_of(names.begin(), names.end(), [&](const std::string& n) { return n.rfind(generated, 0) == 0; })) {
        continue;
      }
      const TopoDS_Face& face = TopoDS::Face(next);
      double a = 0.0, b = 0.0;
      const occ::handle<Geom2d_Curve> on_face = BRep_Tool::CurveOnSurface(side, face, a, b);
      if (on_face.IsNull()) {
        continue;
      }
      const gp_Pnt2d uv = on_face->Value(at);
      TopLoc_Location location;
      const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
      double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
      BRepTools::UVBounds(face, u0, u1, v0, v1);
      double s0 = 0.0, s1 = 0.0, t0 = 0.0, t1 = 0.0;
      surface->Bounds(s0, s1, t0, t1);
      // (Along the rounding: the parameter whose iso-line runs across it,
      // the shorter one.)
      gp_Pnt p;
      gp_Vec du, dv;
      BRepAdaptor_Surface(face, false).D1(uv.X(), uv.Y(), p, du, dv);
      const bool across_v = du.Magnitude() * (u1 - u0) > dv.Magnitude() * (v1 - v0);
      const double first = across_v ? std::max(t0, v0 - 0.05 * (v1 - v0)) : std::max(s0, u0 - 0.05 * (u1 - u0));
      const double last = across_v ? std::min(t1, v1 + 0.05 * (v1 - v0)) : std::min(s1, u1 + 0.05 * (u1 - u0));
      const occ::handle<Geom_Curve> iso = across_v ? surface->UIso(uv.X()) : surface->VIso(uv.Y());
      const occ::handle<Geom2d_Curve> line = across_v ? new Geom2d_Line(gp_Pnt2d(uv.X(), 0.0), gp_Dir2d(0.0, 1.0))
                                                      : new Geom2d_Line(gp_Pnt2d(0.0, uv.Y()), gp_Dir2d(1.0, 0.0));
      cuts.add(face, occ::down_cast<Geom_Curve>(iso->Transformed(location.Transformation())), line, first, last);
    }
  }
  if (cuts.empty()) {
    return std::make_shared<Shape>(result);
  }
  std::vector<Cuts::Pieces> split_faces;
  const occ::handle<BRepTools_ReShape> reshape = new BRepTools_ReShape();
  const TopoDS_Shape split = cuts.apply(result.occt(), split_faces, reshape);
  if (split.IsNull()) {
    return nullptr;
  }
  {
    // (The faces that changed checked: the others are the result's.)
    ShapeMap before;
    TopExp::MapShapes(result.occt(), TopAbs_FACE, before);
    BRep_Builder builder;
    TopoDS_Compound changed;
    builder.MakeCompound(changed);
    for (TopExp_Explorer f(split, TopAbs_FACE); f.More(); f.Next()) {
      if (!before.Contains(f.Current())) {
        builder.Add(changed, f.Current());
      }
    }
    if (!BRepCheck_Analyzer(changed).IsValid()) {
      return nullptr;
    }
  }
  // The pieces' names: a piece of a face over the joined pieces named as
  // the piece it lies on, one of a face generated along their edges as the
  // face generated from the edge it runs along; any other piece keeps its
  // face's names.
  const occ::handle<IntTools_Context> context = new IntTools_Context();
  std::vector<Bnd_Box> along_boxes(along.size());
  for (std::size_t k = 0; k < along.size(); ++k) {
    BRepBndLib::Add(body.edge(along[k]), along_boxes[k]);
  }
  const auto on_piece = [&](int p, const gp_Pnt2d& uv) {
    const TopoDS_Face& piece = body.face(p);
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(piece);
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(piece, u0, u1, v0, v1);
    const double period = surface->IsUPeriodic() ? surface->UPeriod() : 0.0;
    const double shift = period > 0.0 ? period * std::floor((u0 - uv.X()) / period) : 0.0;
    for (double u = uv.X() + shift; u <= std::max(u1, uv.X()) + 1.0e-9; u += period > 0.0 ? period : RealLast()) {
      if (u >= u0 - 1.0e-9 &&
          BRepClass_FaceClassifier(piece, gp_Pnt2d(u, uv.Y()), BRep_Tool::Tolerance(piece)).State() == TopAbs_IN) {
        return true;
      }
      if (period <= 0.0) {
        break;
      }
    }
    return false;
  };
  FaceNamer namer(split);
  std::vector<int> split_indices;
  for (const auto& [face, modified] : split_faces) {
    split_indices.push_back(result.face_index(face));
  }
  namer.carry(*reshape->History(), result, split_indices);
  for (const auto& [face, modified] : split_faces) {
    const NameList& names = result.face_names(result.face_index(face));
    const bool over_pieces =
        std::any_of(names.begin(), names.end(), [&](const std::string& n) { return piece_names.count(n) > 0; });
    const bool along_pieces =
        !over_pieces && std::any_of(names.begin(), names.end(),
                                    [&](const std::string& n) { return n.rfind(generated, 0) == 0; });
    for (const TopoDS_Shape& image : modified) {
      gp_Pnt point;
      gp_Pnt2d uv;
      const bool inside = BOPTools_AlgoTools3D::PointInFace(TopoDS::Face(image), point, uv, context) == 0;
      NameList own = names;
      if (inside && over_pieces) {
        double nearest = kOn;
        for (const int p : faces) {
          const NameList& candidate = body.face_names(p);
          if (std::all_of(candidate.begin(), candidate.end(), [&](const std::string& n) {
                return std::find(names.begin(), names.end(), n) != names.end();
              })) {
            // (On the piece's surface of the same parameters, in one of its
            // periods where it is periodic; else by distance.)
            if (on_piece(p, uv)) {
              own = candidate;
              break;
            }
            const double d = distance_to(point, body.face(p));
            if (d < nearest) {
              nearest = d;
              own = candidate;
            }
          }
        }
      } else if (inside && along_pieces) {
        double nearest = reach;
        Bnd_Box at;
        at.Add(point);
        for (std::size_t k = 0; k < along.size(); ++k) {
          const int e = along[k];
          if (along_boxes[k].Distance(at) > nearest) {
            continue;
          }
          const double d = distance_to(point, body.edge(e));
          if (d < nearest && !body.edge_name(e).empty()) {
            nearest = d;
            own = {face_name(feature, role, body.edge_name(e))};
          }
        }
        // (The whole names of a coil's faces, coil_names.hpp, are those of the
        // joined body's one face: every piece keeps them, mitcad#7056.)
        std::copy_if(names.begin(), names.end(), std::back_inserter(own), [&own](const std::string& name) {
          return names_whole_side(name) && std::find(own.begin(), own.end(), name) == own.end();
        });
      }
      namer.add(image, own, -1);
    }
  }
  return namer.shape();
}

namespace {

bool elementary(GeomAbs_SurfaceType type) {
  return type == GeomAbs_Plane || type == GeomAbs_Cylinder || type == GeomAbs_Cone || type == GeomAbs_Sphere ||
         type == GeomAbs_Torus;
}

// Whether two elementary surfaces (in place) are one within kOneSurface
// and kOneSurfaceAngle, whatever their frames: their axes and centres, and
// their radii and angles, as the same set of points takes them.
bool one_elementary_surface(const BRepAdaptor_Surface& a, const BRepAdaptor_Surface& b) {
  if (a.GetType() != b.GetType()) {
    return false;
  }
  const auto one_axis = [](const gp_Ax1& x, const gp_Ax1& y) {
    return x.Direction().IsParallel(y.Direction(), kOneSurfaceAngle) &&
           gp_Lin(x).Distance(y.Location()) < kOneSurface;
  };
  switch (a.GetType()) {
  case GeomAbs_Plane: {
    const gp_Pln pa = a.Plane();
    const gp_Pln pb = b.Plane();
    return pa.Axis().Direction().IsParallel(pb.Axis().Direction(), kOneSurfaceAngle) &&
           pa.Distance(pb.Location()) < kOneSurface;
  }
  case GeomAbs_Cylinder: {
    const gp_Cylinder ca = a.Cylinder();
    const gp_Cylinder cb = b.Cylinder();
    return one_axis(ca.Axis(), cb.Axis()) && std::abs(ca.Radius() - cb.Radius()) < kOneSurface;
  }
  case GeomAbs_Cone: {
    // (Both nappes through the apex: the angle's sign follows the axis.)
    const gp_Cone ca = a.Cone();
    const gp_Cone cb = b.Cone();
    return one_axis(ca.Axis(), cb.Axis()) && ca.Apex().Distance(cb.Apex()) < kOneSurface &&
           std::abs(std::abs(ca.SemiAngle()) - std::abs(cb.SemiAngle())) < kOneSurfaceAngle;
  }
  case GeomAbs_Sphere: {
    const gp_Sphere sa = a.Sphere();
    const gp_Sphere sb = b.Sphere();
    return sa.Location().Distance(sb.Location()) < kOneSurface && std::abs(sa.Radius() - sb.Radius()) < kOneSurface;
  }
  case GeomAbs_Torus: {
    const gp_Torus ta = a.Torus();
    const gp_Torus tb = b.Torus();
    return one_axis(ta.Axis(), tb.Axis()) && ta.Location().Distance(tb.Location()) < kOneSurface &&
           std::abs(ta.MajorRadius() - tb.MajorRadius()) < kOneSurface &&
           std::abs(ta.MinorRadius() - tb.MinorRadius()) < kOneSurface;
  }
  default:
    return false;
  }
}

// (mitcad#5727) How far (mm) the plane `other` lies from the face `face`
// at most, the face lying on the plane `surface`: measured at the corners
// of the face's bounds in its plane's parameters, which hold the face
// between them; the distance from one plane to another changes linearly
// over a plane, so it is largest at such a corner. Infinite for a face
// without finite bounds.
double plane_deviation_over_bounds(const Bnd_Box2d& bounds, const BRepAdaptor_Surface& surface,
                                   const gp_Pln& other) {
  if (bounds.IsVoid()) {
    return std::numeric_limits<double>::infinity();
  }
  double u0 = 0.0, v0 = 0.0, u1 = 0.0, v1 = 0.0;
  bounds.Get(u0, v0, u1, v1);
  if (Precision::IsInfinite(u0) || Precision::IsInfinite(u1) || Precision::IsInfinite(v0) ||
      Precision::IsInfinite(v1)) {
    return std::numeric_limits<double>::infinity();
  }
  double farthest = 0.0;
  for (const double u : {u0, u1}) {
    for (const double v : {v0, v1}) {
      farthest = std::max(farthest, other.Distance(surface.Value(u, v)));
    }
  }
  return farthest;
}

// The face's bounds in its surface's parameters (plane_deviation_over_bounds
// measures at their corners). Its every edge's curve on it is gone through:
// a caller that asks it for many edges of one face keeps it (mitcad#5889).
Bnd_Box2d uv_bounds(const TopoDS_Face& face) {
  Bnd_Box2d bounds;
  BRepTools::AddUVBounds(face, bounds);
  return bounds;
}

double plane_deviation_over_face(const TopoDS_Face& face, const BRepAdaptor_Surface& surface, const gp_Pln& other) {
  return plane_deviation_over_bounds(uv_bounds(face), surface, other);
}

// (mitcad#5727) Whether two faces on planes lie on one plane: each face,
// over its bounds, within kOneSurface of the other's plane
// (plane_deviation_over_face). Coplanarity of two plane faces is judged by
// that largest deviation, not by the angle between the planes: an angle
// limit is too strict for small faces and too loose for large ones. The
// side of an extrusion whose sketch's solve turned it 1.2e-8 rad lies
// within 1e-7 mm of the plane of the face beside it over both faces, where
// the file has one face. Each face given by its bounds in its plane's
// parameters (uv_bounds), which the caller keeps (mitcad#5889).
bool one_plane_over_faces(const Bnd_Box2d& ba, const BRepAdaptor_Surface& sa, const Bnd_Box2d& bb,
                          const BRepAdaptor_Surface& sb) {
  if (sa.GetType() != GeomAbs_Plane || sb.GetType() != GeomAbs_Plane) {
    return false;
  }
  return plane_deviation_over_bounds(ba, sa, sb.Plane()) < kOneSurface &&
         plane_deviation_over_bounds(bb, sb, sa.Plane()) < kOneSurface;
}

// Whether an edge on a rounding's surface runs along the rounding, not
// across it: a line along a cylinder's axis, a circle round a torus's axis
// (within 1e-6 rad and kOneSurface). Two roundings of one fillet meet so
// in a full round, a strip as wide as twice the radius rounded along both
// its long edges: the strip is used up, and the geometry kernel's two
// quarter cylinders meet along its middle line, where the bodies the files
// store have one half cylinder (mitcad#4762). The faces at that line's
// ends close the rounding's ends; no contact passes from one face onto
// another there.
bool along_the_rounding(const TopoDS_Edge& edge, const BRepAdaptor_Surface& surface) {
  constexpr double kAlongAngle = 1.0e-6;
  const BRepAdaptor_Curve curve(edge);
  if (surface.GetType() == GeomAbs_Cylinder && curve.GetType() == GeomAbs_Line) {
    return curve.Line().Direction().IsParallel(surface.Cylinder().Axis().Direction(), kAlongAngle);
  }
  if (surface.GetType() == GeomAbs_Torus && curve.GetType() == GeomAbs_Circle) {
    const gp_Ax1 axis = surface.Torus().Axis();
    const gp_Circ circle = curve.Circle();
    return circle.Axis().Direction().IsParallel(axis.Direction(), kAlongAngle) &&
           gp_Lin(axis).Distance(circle.Location()) < kOneSurface;
  }
  return false;
}

// The parameters on an elementary surface (in place) of a point on it.
gp_Pnt2d parameters_on(const BRepAdaptor_Surface& surface, const gp_Pnt& point) {
  double u = 0.0;
  double v = 0.0;
  switch (surface.GetType()) {
  case GeomAbs_Plane:
    ElSLib::Parameters(surface.Plane(), point, u, v);
    break;
  case GeomAbs_Cylinder:
    ElSLib::Parameters(surface.Cylinder(), point, u, v);
    break;
  case GeomAbs_Cone:
    ElSLib::Parameters(surface.Cone(), point, u, v);
    break;
  case GeomAbs_Sphere:
    ElSLib::Parameters(surface.Sphere(), point, u, v);
    break;
  case GeomAbs_Torus:
    ElSLib::Parameters(surface.Torus(), point, u, v);
    break;
  case GeomAbs_SurfaceOfRevolution: {
    // (By projection onto the surface in its own frame: the meridian's
    // parameter has no closed form, mitcad#4831.)
    try {
      OCC_CATCH_SIGNALS
      const occ::handle<Geom_Surface>& own = surface.GeomSurfaceOriginal();
      GeomAPI_ProjectPointOnSurf projection(point.Transformed(surface.Trsf().Inverted()), own);
      if (projection.IsDone() && projection.NbPoints() > 0) {
        projection.LowerDistanceParameters(u, v);
      }
    } catch (const Standard_Failure&) {
      u = 0.0;
      v = 0.0;
    }
    break;
  }
  default:
    break;
  }
  return gp_Pnt2d(u, v);
}

// The surface of revolution a face lies on, in the face's own frame (its
// location, set in `location`, not applied), with the whole curve its
// meridian was trimmed from (a profile arc's circle) as its meridian: the
// same points over the face's parameters, which are the trimmed curve's,
// and those of the rest of that curve too. `widened` tells whether the
// meridian was trimmed. Null on other surfaces (mitcad#4831).
occ::handle<Geom_SurfaceOfRevolution> whole_revolution(const TopoDS_Face& face, TopLoc_Location& location,
                                                       bool& widened) {
  widened = false;
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  const occ::handle<Geom_RectangularTrimmedSurface> trimmed_surface =
      occ::down_cast<Geom_RectangularTrimmedSurface>(surface);
  if (!trimmed_surface.IsNull()) {
    surface = trimmed_surface->BasisSurface();
  }
  const occ::handle<Geom_SurfaceOfRevolution> revolution = occ::down_cast<Geom_SurfaceOfRevolution>(surface);
  if (revolution.IsNull()) {
    return revolution;
  }
  const occ::handle<Geom_TrimmedCurve> trimmed = occ::down_cast<Geom_TrimmedCurve>(revolution->BasisCurve());
  if (trimmed.IsNull()) {
    return revolution;
  }
  widened = true;
  return new Geom_SurfaceOfRevolution(trimmed->BasisCurve(), revolution->Axis());
}

// Whether two faces on surfaces of revolution lie on one surface: their
// axes on one line (either way along it) within kOneSurface and
// kOneSurfaceAngle, and points over each face's parameters on the other's
// surface with its whole meridian (whole_revolution) within kOneSurface
// (mitcad#4831: a mirror's copy of a profile arc swept round a path's arc
// beside the arc's own sweep, the two halves of one face of the bodies the
// files store).
bool one_revolution_surface(const TopoDS_Face& a, const TopoDS_Face& b) {
  const BRepAdaptor_Surface sa(a, false);
  const BRepAdaptor_Surface sb(b, false);
  if (sa.GetType() != GeomAbs_SurfaceOfRevolution || sb.GetType() != GeomAbs_SurfaceOfRevolution) {
    return false;
  }
  try {
    OCC_CATCH_SIGNALS
    const gp_Ax1 xa = sa.AxeOfRevolution();
    const gp_Ax1 xb = sb.AxeOfRevolution();
    if (!xa.Direction().IsParallel(xb.Direction(), kOneSurfaceAngle) ||
        gp_Lin(xa).Distance(xb.Location()) >= kOneSurface) {
      return false;
    }
    const auto on_other = [](const TopoDS_Face& face, const BRepAdaptor_Surface& own, const TopoDS_Face& other) {
      TopLoc_Location location;
      bool widened = false;
      const occ::handle<Geom_Surface> whole = whole_revolution(other, location, widened);
      if (whole.IsNull()) {
        return false;
      }
      const gp_Trsf back = location.Transformation().Inverted();
      double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
      BRepTools::UVBounds(face, u0, u1, v0, v1);
      for (const double s : {0.2, 0.5, 0.8}) {
        for (const double t : {0.2, 0.5, 0.8}) {
          const gp_Pnt point = own.Value(u0 + s * (u1 - u0), v0 + t * (v1 - v0)).Transformed(back);
          GeomAPI_ProjectPointOnSurf projection(point, whole);
          if (!projection.IsDone() || projection.NbPoints() == 0 || projection.LowerDistance() >= kOneSurface) {
            return false;
          }
        }
      }
      return true;
    };
    return on_other(b, sb, a) && on_other(a, sa, b);
  } catch (const Standard_Failure&) {
    return false;
  }
}

// `face` (on a surface of revolution) on the same surface with its whole
// meridian (whole_revolution): its edges' curves on it as they were (the
// parameters are the same). `face` itself where the meridian is whole
// already; null where an edge has no curve on its surface.
TopoDS_Face on_whole_revolution(const TopoDS_Face& face) {
  TopLoc_Location location;
  bool widened = false;
  const occ::handle<Geom_SurfaceOfRevolution> whole = whole_revolution(face, location, widened);
  if (whole.IsNull() || !widened) {
    return face;
  }
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  BRep_Builder builder;
  TopoDS_Face moved;
  builder.MakeFace(moved, whole, location, BRep_Tool::Tolerance(forward));
  ShapeMap done;
  for (TopExp_Explorer x(forward, TopAbs_EDGE); x.More(); x.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(x.Current().Oriented(TopAbs_FORWARD));
    const int known = done.Extent();
    if (done.Add(edge) <= known) {
      continue;
    }
    double f = 0.0, l = 0.0;
    const double tolerance = BRep_Tool::Tolerance(edge);
    const occ::handle<Geom2d_Curve> c1 = BRep_Tool::CurveOnSurface(edge, forward, f, l);
    if (c1.IsNull()) {
      return TopoDS_Face();
    }
    if (BRep_Tool::IsClosed(edge, forward)) {
      double g = 0.0, h = 0.0;
      const occ::handle<Geom2d_Curve> c2 =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Reversed()), forward, g, h);
      if (c2.IsNull()) {
        return TopoDS_Face();
      }
      builder.UpdateEdge(edge, c1, c2, moved, tolerance);
    } else {
      builder.UpdateEdge(edge, c1, moved, tolerance);
    }
    builder.Range(edge, moved, f, l);
  }
  for (TopoDS_Iterator w(forward); w.More(); w.Next()) {
    builder.Add(moved, w.Value());
  }
  moved.Orientation(face.Orientation());
  return moved;
}

// A surface kind's name, for the trace.
const char* kind_name(GeomAbs_SurfaceType type) {
  switch (type) {
  case GeomAbs_Plane:
    return "plane";
  case GeomAbs_Cylinder:
    return "cylinder";
  case GeomAbs_Cone:
    return "cone";
  case GeomAbs_Sphere:
    return "sphere";
  case GeomAbs_Torus:
    return "torus";
  case GeomAbs_BSplineSurface:
    return "B-spline surface";
  case GeomAbs_BezierSurface:
    return "Bezier surface";
  case GeomAbs_SurfaceOfRevolution:
    return "surface of revolution";
  case GeomAbs_SurfaceOfExtrusion:
    return "surface of extrusion";
  case GeomAbs_OffsetSurface:
    return "offset surface";
  default:
    return "other surface";
  }
}

// The face's normal (out of its material) at a point on its elementary
// surface; none where the surface has none (a cone's apex, a pole).
std::optional<gp_Dir> normal_at(const TopoDS_Face& face, const BRepAdaptor_Surface& surface, const gp_Pnt& point) {
  if (!elementary(surface.GetType())) {
    return std::nullopt;
  }
  const gp_Pnt2d uv = parameters_on(surface, point);
  gp_Pnt at;
  gp_Vec du;
  gp_Vec dv;
  surface.D1(uv.X(), uv.Y(), at, du, dv);
  gp_Vec normal = du.Crossed(dv);
  if (normal.Magnitude() < 1.0e-12) {
    return std::nullopt;
  }
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  return gp_Dir(normal);
}

// A face on the linear extrusion of a B-spline curve (a sketch spline's
// piece drawn out by an extrusion): that curve and its direction in place
// (the face's location applied), the curve's parameters its own
// (mitcad#2930). None on other surfaces, and on a periodic curve.
struct SplineExtrusion {
  occ::handle<Geom_BSplineCurve> curve;
  gp_Dir direction;
};

std::optional<SplineExtrusion> spline_extrusion(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  const occ::handle<Geom_SurfaceOfLinearExtrusion> extrusion = occ::down_cast<Geom_SurfaceOfLinearExtrusion>(surface);
  if (extrusion.IsNull()) {
    return std::nullopt;
  }
  occ::handle<Geom_Curve> basis = extrusion->BasisCurve();
  if (const occ::handle<Geom_TrimmedCurve> trimmed = occ::down_cast<Geom_TrimmedCurve>(basis); !trimmed.IsNull()) {
    basis = trimmed->BasisCurve();
  }
  const occ::handle<Geom_BSplineCurve> spline = occ::down_cast<Geom_BSplineCurve>(basis);
  if (spline.IsNull() || spline->IsPeriodic()) {
    return std::nullopt;
  }
  SplineExtrusion out{occ::down_cast<Geom_BSplineCurve>(spline->Copy()), extrusion->Direction()};
  if (!location.IsIdentity()) {
    out.curve->Transform(location.Transformation());
    out.direction.Transform(location.Transformation());
  }
  return out;
}

// Whether `b`'s curve goes on from `a`'s end as one B-spline does across a
// knot (exactly: one spline's pieces, mitcad#2930): drawn out the same way,
// of one degree and not rational, `b` starting at the parameter and the
// point `a` ends at, their derivatives up to one less than the degree the
// same there. Sides of one sketch curve (`one_curve`: the pieces of one
// curve the profile's regions split) need their tangents the same way
// there only, within kSplineJointAngle: the curve may have a knot of lower
// continuity there, where its curvature jumps (a spline the reader joins
// from the file's pieces), and is still one face of the file (mitcad#2930:
// a bar's spline outline, split where an arc crossing it ended, stayed in
// two faces). Two curves of a sketch that meet stay two faces however
// smoothly they meet (a glyph's outline curves). The joined curve keeps
// the joint's knot `degree` times, so it is both pieces exactly whatever
// their continuity.
constexpr double kSplineJointAngle = 1.0e-3;

bool continues(const SplineExtrusion& a, const SplineExtrusion& b, bool one_curve) {
  const Geom_BSplineCurve& ca = *a.curve;
  const Geom_BSplineCurve& cb = *b.curve;
  if (!a.direction.IsEqual(b.direction, kOneSurfaceAngle) || ca.Degree() != cb.Degree() || ca.IsRational() ||
      cb.IsRational()) {
    return false;
  }
  const double t = ca.LastParameter();
  if (std::abs(t - cb.FirstParameter()) > 1.0e-12 * std::max(1.0, std::abs(t)) ||
      ca.EndPoint().Distance(cb.StartPoint()) > kOneSurface) {
    return false;
  }
  if (one_curve) {
    const gp_Vec da = ca.DN(t, 1);
    const gp_Vec db = cb.DN(t, 1);
    return da.Magnitude() > 1.0e-12 && db.Magnitude() > 1.0e-12 &&
           gp_Dir(da).IsEqual(gp_Dir(db), kSplineJointAngle);
  }
  for (int n = 1; n < ca.Degree(); ++n) {
    const gp_Vec da = ca.DN(t, n);
    const gp_Vec db = cb.DN(t, n);
    if (da.Subtracted(db).Magnitude() > 1.0e-9 * std::max(1.0, da.Magnitude())) {
      return false;
    }
  }
  return true;
}

// The sketch curves whose sides a face's names make it (`F2:side(c108[c105,
// c101])` is curve c108 of feature F2), for `continues`'s `one_curve`.
std::vector<std::string> side_curves(const NameList& names) {
  std::vector<std::string> out;
  for (const std::string& name : names) {
    const std::size_t side = name.find(":side(");
    if (side == std::string::npos) {
      continue;
    }
    const std::size_t from = side + 6;
    const std::size_t to = name.find_first_of("[)#", from);
    if (to == std::string::npos || to == from) {
      continue;
    }
    out.push_back(name.substr(0, side) + ":" + name.substr(from, to - from));
  }
  return out;
}

bool one_sketch_curve(const NameList& a, const NameList& b) {
  const std::vector<std::string> ca = side_curves(a);
  const std::vector<std::string> cb = side_curves(b);
  return std::any_of(ca.begin(), ca.end(),
                     [&cb](const std::string& c) { return std::find(cb.begin(), cb.end(), c) != cb.end(); });
}

// (mitcad#5840) Whether every name of a face makes it the side of a curve
// of a sketch (`F144:side(c37[c40,c38+c46])`, a pattern's copy `…#k` too),
// and nothing else: not a side along a model edge (`side(E{…})`) or a
// letter of a text (`side(t…)`), and no rounding, chamfer or stored face
// named on it (a name whose operation is another, `F9:chamfer(E{…|F3:
// side(c1)})`, has its first `(` before the side).
bool only_sketch_curve_sides(const NameList& names) {
  if (names.empty()) {
    return false;
  }
  for (const std::string& name : names) {
    const std::size_t side = name.find(":side(c");
    if (side == std::string::npos || name.find('(') < side || side + 7 >= name.size() || name[side + 7] < '0' ||
        name[side + 7] > '9') {
      return false;
    }
  }
  return true;
}

// (mitcad#5840) Whether two faces are sides of two different sketch curves
// and nothing else (only_sketch_curve_sides, no curve of one feature in
// both, one_sketch_curve). Such faces lie where the sketches draw their
// curves, and the replay draws a sketch at the coordinates the file stores
// for it, so a turn between two such planes is the file's own: the bodies
// the files store keep the sides of two lines apart unless the lines lie
// on one line. Two sides 3.3e-9 rad apart that lie within 1.1e-7 mm of
// each other's plane over 32 mm stay two faces there, where a side of a
// line whose end the replay's solve moved 3.07e-7 mm onto a projected
// edge's end lies 1.2e-8 rad off the chamfer's bevel beside it, which the
// file has as one face with it.
bool sides_of_two_sketch_curves(const NameList& a, const NameList& b) {
  return only_sketch_curve_sides(a) && only_sketch_curve_sides(b) && !one_sketch_curve(a, b);
}

// The face's normal (out of its material) at the middle of an edge of it,
// by the edge's curve on the face's surface (any surface).
std::optional<gp_Dir> normal_on_edge(const TopoDS_Face& face, const TopoDS_Edge& edge) {
  double f = 0.0;
  double l = 0.0;
  const occ::handle<Geom2d_Curve> c = BRep_Tool::CurveOnSurface(edge, face, f, l);
  if (c.IsNull()) {
    return std::nullopt;
  }
  const gp_Pnt2d uv = c->Value(0.5 * (f + l));
  const BRepAdaptor_Surface surface(face, false);
  gp_Pnt at;
  gp_Vec du;
  gp_Vec dv;
  surface.D1(uv.X(), uv.Y(), at, du, dv);
  gp_Vec normal = du.Crossed(dv);
  if (normal.Magnitude() < 1.0e-12) {
    return std::nullopt;
  }
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  return gp_Dir(normal);
}

// The face's normal (out of its material) at a vertex of it, by the
// vertex's parameters on the face's surface (any surface; mitcad#4936).
std::optional<gp_Dir> normal_at_vertex(const TopoDS_Face& face, const TopoDS_Vertex& vertex) {
  try {
    const gp_Pnt2d uv = BRep_Tool::Parameters(vertex, face);
    const BRepAdaptor_Surface surface(face, false);
    gp_Pnt at;
    gp_Vec du;
    gp_Vec dv;
    surface.D1(uv.X(), uv.Y(), at, du, dv);
    gp_Vec normal = du.Crossed(dv);
    if (normal.Magnitude() < 1.0e-12) {
      return std::nullopt;
    }
    if (face.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    return gp_Dir(normal);
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
}

// (Below, with on_joined_spline_surface.)
void carry_continuities(const TopoDS_Edge& edge, const TopoDS_Face& from, const TopoDS_Face& to);

// The pieces of one extruded spline's side (continues, in any order) on
// one surface: their curves joined into one B-spline with their own
// parameters (the poles end to end, each join's knot `degree` times, which
// is the same curve), drawn out along their direction, and each piece on it
// with its edges' curves on its surface as they were (the parameters are
// the same). Empty where the pieces do not chain end to end or the curve is
// not built (mitcad#2930).
std::vector<TopoDS_Face> on_joined_extrusion(const std::vector<TopoDS_Face>& pieces) {
  std::vector<std::pair<SplineExtrusion, std::size_t>> parts;
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    const std::optional<SplineExtrusion> s = spline_extrusion(pieces[i]);
    if (!s) {
      return {};
    }
    parts.emplace_back(*s, i);
  }
  std::sort(parts.begin(), parts.end(), [](const auto& x, const auto& y) {
    return x.first.curve->FirstParameter() < y.first.curve->FirstParameter();
  });
  // (The group's joints were each checked as they were found, the pieces
  // of one sketch curve by their tangents only: in order here, end to end.)
  for (std::size_t k = 1; k < parts.size(); ++k) {
    if (!continues(parts[k - 1].first, parts[k].first, true)) {
      return {};
    }
  }
  const int degree = parts.front().first.curve->Degree();
  std::vector<gp_Pnt> poles;
  std::vector<double> knots;
  std::vector<int> multiplicities;
  for (std::size_t k = 0; k < parts.size(); ++k) {
    const Geom_BSplineCurve& c = *parts[k].first.curve;
    for (int i = k == 0 ? 1 : 2; i <= c.NbPoles(); ++i) {
      poles.push_back(c.Pole(i));
    }
    for (int i = 1; i <= c.NbKnots(); ++i) {
      if (k > 0 && i == 1) {
        // (The join's knot: the end knot before it, `degree` times.)
        multiplicities.back() = degree;
        continue;
      }
      knots.push_back(c.Knot(i));
      multiplicities.push_back(c.Multiplicity(i));
    }
  }
  occ::handle<Geom_SurfaceOfLinearExtrusion> surface;
  try {
    OCC_CATCH_SIGNALS
    NCollection_Array1<gp_Pnt> p(1, static_cast<int>(poles.size()));
    for (std::size_t i = 0; i < poles.size(); ++i) {
      p.SetValue(static_cast<int>(i) + 1, poles[i]);
    }
    NCollection_Array1<double> t(1, static_cast<int>(knots.size()));
    NCollection_Array1<int> m(1, static_cast<int>(knots.size()));
    for (std::size_t i = 0; i < knots.size(); ++i) {
      t.SetValue(static_cast<int>(i) + 1, knots[i]);
      m.SetValue(static_cast<int>(i) + 1, multiplicities[i]);
    }
    const occ::handle<Geom_BSplineCurve> joined = new Geom_BSplineCurve(p, t, m, degree);
    surface = new Geom_SurfaceOfLinearExtrusion(joined, parts.front().first.direction);
  } catch (const Standard_Failure&) {
    return {};
  }
  // (Each piece's curve is the joined one over its parameters: checked at
  // its middle.)
  for (const auto& entry : parts) {
    const SplineExtrusion& part = entry.first;
    const double mid = 0.5 * (part.curve->FirstParameter() + part.curve->LastParameter());
    if (surface->BasisCurve()->Value(mid).Distance(part.curve->Value(mid)) > kOneSurface) {
      return {};
    }
  }
  std::vector<TopoDS_Face> out(pieces.size());
  BRep_Builder builder;
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    const TopoDS_Face forward = TopoDS::Face(pieces[i].Oriented(TopAbs_FORWARD));
    TopoDS_Face moved;
    builder.MakeFace(moved, surface, TopLoc_Location(), BRep_Tool::Tolerance(forward));
    ShapeMap done;
    for (TopExp_Explorer x(forward, TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(x.Current().Oriented(TopAbs_FORWARD));
      const int known = done.Extent();
      if (done.Add(edge) <= known) {
        continue;
      }
      double f = 0.0;
      double l = 0.0;
      const double tolerance = BRep_Tool::Tolerance(edge);
      if (BRep_Tool::IsClosed(edge, forward)) {
        const occ::handle<Geom2d_Curve> c1 = BRep_Tool::CurveOnSurface(edge, forward, f, l);
        const occ::handle<Geom2d_Curve> c2 =
            BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Reversed()), forward, f, l);
        if (c1.IsNull() || c2.IsNull()) {
          return {};
        }
        builder.UpdateEdge(edge, c1, c2, moved, tolerance);
      } else {
        const occ::handle<Geom2d_Curve> c = BRep_Tool::CurveOnSurface(edge, forward, f, l);
        if (c.IsNull()) {
          return {};
        }
        builder.UpdateEdge(edge, c, moved, tolerance);
      }
      builder.Range(edge, moved, f, l);
      if (!BRep_Tool::Degenerated(edge)) {
        builder.SameParameter(edge, false);
        BRepLib::SameParameter(edge, tolerance);
      }
      // (mitcad#5401) Its continuities with the piece's neighbours (a side
      // going on smoothly into the next side of the profile) kept for the
      // piece on the joined extrusion, as on_joined_spline_surface keeps
      // them (mitcad#5396).
      carry_continuities(edge, forward, moved);
    }
    for (TopoDS_Iterator w(forward); w.More(); w.Next()) {
      builder.Add(moved, w.Value());
    }
    BRepLib::UpdateTolerances(moved, false);
    moved.Orientation(pieces[i].Orientation());
    out[i] = moved;
  }
  return out;
}

// (mitcad#4936) The B-spline surface a face lies on, in place (the face's
// location applied); null on other surfaces.
occ::handle<Geom_BSplineSurface> spline_in_place(const TopoDS_Face& face) {
  return occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(face));
}

// (mitcad#5267) The parameter along u of `to` at the point of `from`'s
// parameter `u`, the two ranges of u mapped linearly onto each other.
double u_mapped(const occ::handle<Geom_BSplineSurface>& from, const occ::handle<Geom_BSplineSurface>& to, double u) {
  double fu0 = 0.0, fu1 = 0.0, fv0 = 0.0, fv1 = 0.0, tu0 = 0.0, tu1 = 0.0, tv0 = 0.0, tv1 = 0.0;
  from->Bounds(fu0, fu1, fv0, fv1);
  to->Bounds(tu0, tu1, tv0, tv1);
  return tu0 + (u - fu0) * (tu1 - tu0) / (fu1 - fu0);
}

// (mitcad#4936) Whether `b` goes on from `a` along v as a rounding's
// surface goes on from one piece to the next: of one degree and the same
// knots along u, neither periodic, both rational or neither, and `b`'s
// first row along v on `a`'s last within kOneSurface at points over u, u
// running the same way. The geometry kernel may make one rounding face's
// surface in pieces of their own (each its own approximation of the rolling
// ball's sweep, of other degrees and knots along v), which meet so along
// the section between them. (mitcad#5267) The knots along u are compared
// over each piece's range of u, the ranges mapped linearly onto each other:
// the kernel gives each piece's sections a range of u of its own (one
// rounding's two pieces over 0 to 0.791145 and 0 to 0.791148), and a
// B-spline's knots mapped linearly leave its surface as it is.
bool spline_goes_on(const occ::handle<Geom_BSplineSurface>& a, const occ::handle<Geom_BSplineSurface>& b) {
  if (a.IsNull() || b.IsNull() || a->UDegree() != b->UDegree() || a->NbUKnots() != b->NbUKnots() ||
      a->NbUPoles() != b->NbUPoles() || a->IsUPeriodic() || a->IsVPeriodic() || b->IsUPeriodic() ||
      b->IsVPeriodic() || (a->IsURational() || a->IsVRational()) != (b->IsURational() || b->IsVRational())) {
    return false;
  }
  double au0 = 0.0, au1 = 0.0, av0 = 0.0, av1 = 0.0, bu0 = 0.0, bu1 = 0.0, bv0 = 0.0, bv1 = 0.0;
  a->Bounds(au0, au1, av0, av1);
  b->Bounds(bu0, bu1, bv0, bv1);
  if (!(au1 > au0) || !(bu1 > bu0)) {
    return false;
  }
  // (mitcad#5884: other ranges left apart only for comparisons.)
  if (join_spline_pieces_same_u_only() && (au0 != bu0 || au1 != bu1)) {
    return false;
  }
  for (int i = 1; i <= a->NbUKnots(); ++i) {
    const double ka = (a->UKnot(i) - au0) / (au1 - au0);
    const double kb = (b->UKnot(i) - bu0) / (bu1 - bu0);
    if (std::abs(ka - kb) > 1.0e-9 || a->UMultiplicity(i) != b->UMultiplicity(i)) {
      return false;
    }
  }
  for (int k = 0; k <= 10; ++k) {
    const double u = au0 + 0.1 * k * (au1 - au0);
    if (a->Value(u, av1).Distance(b->Value(u_mapped(a, b, u), bv0)) > kOneSurface) {
      return false;
    }
  }
  return true;
}

// (mitcad#5396) The continuities `edge` stores between the face `from` and
// its neighbours (a rounding's G1 along its boundary with the faces it
// rounds) stored again with the face `to` in `from`'s place. An edge keys
// its continuities by the faces' surfaces: a piece moved onto the joined
// surface (on_joined_spline_surface; on_joined_extrusion too, mitcad#5401)
// left the rounding's boundary edges
// with none for the joined face, the drawings found them anew by their own
// test, and in the isometric view of a reported Y tube's drawing a stretch
// of the crotch rounding's tangent edge was no longer drawn.
void carry_continuities(const TopoDS_Edge& edge, const TopoDS_Face& from, const TopoDS_Face& to) {
  TopLoc_Location from_location;
  TopLoc_Location to_location;
  const occ::handle<Geom_Surface>& from_surface = BRep_Tool::Surface(from, from_location);
  const occ::handle<Geom_Surface>& to_surface = BRep_Tool::Surface(to, to_location);
  if (from_surface.IsNull() || to_surface.IsNull()) {
    return;
  }
  // (As the edge stores them: relative to its own location.)
  from_location = from_location.Predivided(edge.Location());
  to_location = to_location.Predivided(edge.Location());
  struct Stored {
    occ::handle<Geom_Surface> s1;
    occ::handle<Geom_Surface> s2;
    TopLoc_Location l1;
    TopLoc_Location l2;
    GeomAbs_Shape continuity;
  };
  std::vector<Stored> carried;
  const auto* stored = static_cast<const BRep_TEdge*>(edge.TShape().get());
  for (const occ::handle<BRep_CurveRepresentation>& curve : stored->Curves()) {
    if (!curve->IsRegularity()) {
      continue;
    }
    const bool first = curve->Surface() == from_surface && curve->Location() == from_location;
    const bool second = curve->Surface2() == from_surface && curve->Location2() == from_location;
    if (!first && !second) {
      continue;
    }
    carried.push_back({first ? to_surface : curve->Surface(), second ? to_surface : curve->Surface2(),
                       first ? to_location : curve->Location(), second ? to_location : curve->Location2(),
                       curve->Continuity()});
  }
  // (The builder takes the locations relative to the edge's own: given
  // the edge without one, they are stored as they are.)
  TopoDS_Edge bare = edge;
  bare.Location(TopLoc_Location());
  BRep_Builder builder;
  for (const Stored& c : carried) {
    builder.Continuity(bare, c.s1, c.s2, c.l1, c.l2, c.continuity);
  }
}

// (mitcad#4936) The pieces of one rounding face on B-spline surfaces of
// their own that go on from one another along v (spline_goes_on, in a
// chain) on one surface: theirs joined end to end (each after the first
// raised to the highest degree along v, which keeps its points and
// parameters, and moved along v to start where the one before ends; the
// joint's knot `degree` times, so the joined surface is each piece's
// exactly but for the joint's row, the one before's), each piece on it
// with its edges' curves on its surface moved along v as its surface was.
// (mitcad#5267) Each piece after the first has its knots along u mapped
// linearly onto the first's range of u (spline_goes_on), and its edges'
// curves on it mapped along u the same way.
// Empty where they do not chain or a piece's points are not the joined
// surface's within kOneSurface.
std::vector<TopoDS_Face> on_joined_spline_surface(const std::vector<TopoDS_Face>& pieces, std::string& why) {
  const std::size_t n = pieces.size();
  std::vector<occ::handle<Geom_BSplineSurface>> surfaces;
  for (const TopoDS_Face& piece : pieces) {
    surfaces.push_back(spline_in_place(piece));
    if (surfaces.back().IsNull()) {
      why = "a piece is not on a B-spline surface";
      return {};
    }
  }
  std::vector<std::size_t> order{0};
  std::vector<char> used(n, 0);
  used[0] = 1;
  bool grown = true;
  while (grown && order.size() < n) {
    grown = false;
    for (std::size_t i = 0; i < n && !grown; ++i) {
      if (used[i] != 0) {
        continue;
      }
      if (spline_goes_on(surfaces[order.back()], surfaces[i])) {
        order.push_back(i);
        used[i] = 1;
        grown = true;
      } else if (spline_goes_on(surfaces[i], surfaces[order.front()])) {
        order.insert(order.begin(), i);
        used[i] = 1;
        grown = true;
      }
    }
  }
  if (order.size() != n) {
    why = "the pieces' surfaces do not go on from one another along v";
    return {};
  }
  int degree = 0;
  for (const auto& s : surfaces) {
    degree = std::max(degree, s->VDegree());
  }
  std::vector<double> shifts(n, 0.0);
  // (Each piece's u on the joined surface: scales[i] u + offsets[i].)
  std::vector<double> scales(n, 1.0);
  std::vector<double> offsets(n, 0.0);
  std::vector<occ::handle<Geom_Surface>> chain;
  occ::handle<Geom_Surface> joined;
  try {
    OCC_CATCH_SIGNALS
    double end = 0.0;
    const occ::handle<Geom_BSplineSurface>& first = surfaces[order.front()];
    double ru0 = 0.0, ru1 = 0.0, rv0 = 0.0, rv1 = 0.0;
    first->Bounds(ru0, ru1, rv0, rv1);
    for (std::size_t k = 0; k < n; ++k) {
      const std::size_t i = order[k];
      occ::handle<Geom_BSplineSurface> s = occ::down_cast<Geom_BSplineSurface>(surfaces[i]->Copy());
      if (s->VDegree() < degree) {
        s->IncreaseDegree(s->UDegree(), degree);
      }
      double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
      s->Bounds(u0, u1, v0, v1);
      if (k > 0 && (u0 != ru0 || u1 != ru1)) {
        scales[i] = (ru1 - ru0) / (u1 - u0);
        offsets[i] = ru0 - scales[i] * u0;
        if (import_trace_on()) {
          // (mitcad#5044)
          std::fprintf(stderr, "geometry: a B-spline piece's u %.9g..%.9g taken onto the first piece's %.9g..%.9g\n",
                       u0, u1, ru0, ru1);
        }
        NCollection_Array1<double> knots(1, s->NbUKnots());
        for (int j = 1; j <= s->NbUKnots(); ++j) {
          // (The ends exactly the first piece's.)
          knots.SetValue(j, j == 1                ? ru0
                            : j == s->NbUKnots() ? ru1
                                                 : scales[i] * s->UKnot(j) + offsets[i]);
        }
        s->SetUKnots(knots);
      }
      if (k > 0 && std::abs(end - v0) > 0.0) {
        shifts[i] = end - v0;
        NCollection_Array1<double> knots(1, s->NbVKnots());
        for (int j = 1; j <= s->NbVKnots(); ++j) {
          // (The first exactly where the one before ends.)
          knots.SetValue(j, j == 1 ? end : s->VKnot(j) + shifts[i]);
        }
        s->SetVKnots(knots);
      }
      end = v1 + shifts[i];
      chain.push_back(s);
    }
    joined = one_surface(chain);
  } catch (const Standard_Failure&) {
    joined.Nullify();
  }
  if (joined.IsNull()) {
    why = "their surfaces do not join (weights or degrees)";
    return {};
  }
  // (Each piece's points over its parameters on the joined surface.)
  for (std::size_t i = 0; i < n; ++i) {
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(pieces[i], u0, u1, v0, v1);
    for (int p = 0; p <= 4; ++p) {
      for (int q = 0; q <= 4; ++q) {
        const double u = u0 + 0.25 * p * (u1 - u0);
        const double v = v0 + 0.25 * q * (v1 - v0);
        const double gap =
            surfaces[i]->Value(u, v).Distance(joined->Value(scales[i] * u + offsets[i], v + shifts[i]));
        if (gap > kOneSurface) {
          char text[120];
          std::snprintf(text, sizeof text, "a piece's points lie %.3g mm off the joined surface", gap);
          why = text;
          return {};
        }
      }
    }
  }
  std::vector<TopoDS_Face> out(n);
  BRep_Builder builder;
  for (std::size_t i = 0; i < n; ++i) {
    const TopoDS_Face forward = TopoDS::Face(pieces[i].Oriented(TopAbs_FORWARD));
    const gp_Vec2d shift(0.0, shifts[i]);
    const double scale = scales[i];
    const double offset = offsets[i];
    // (Along u mapped as the piece's knots were: the curve as a B-spline
    // over its edge's range, its poles mapped, which keeps its parameters.)
    const auto moved_curve = [&shift, scale, offset](const occ::handle<Geom2d_Curve>& c, double f,
                                                     double l) -> occ::handle<Geom2d_Curve> {
      if (scale == 1.0 && offset == 0.0) {
        if (shift.Magnitude() == 0.0) {
          return c;
        }
        return occ::down_cast<Geom2d_Curve>(c->Translated(shift));
      }
      const occ::handle<Geom2d_BSplineCurve> spline = spline_2d(c, f, l);
      for (int j = 1; j <= spline->NbPoles(); ++j) {
        const gp_Pnt2d p = spline->Pole(j);
        spline->SetPole(j, gp_Pnt2d(scale * p.X() + offset, p.Y() + shift.Y()));
      }
      return occ::handle<Geom2d_Curve>(spline);
    };
    TopoDS_Face moved;
    builder.MakeFace(moved, joined, TopLoc_Location(), BRep_Tool::Tolerance(forward));
    ShapeMap done;
    for (TopExp_Explorer x(forward, TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(x.Current().Oriented(TopAbs_FORWARD));
      const int known = done.Extent();
      if (done.Add(edge) <= known) {
        continue;
      }
      double f = 0.0;
      double l = 0.0;
      const double tolerance = BRep_Tool::Tolerance(edge);
      if (BRep_Tool::IsClosed(edge, forward)) {
        const occ::handle<Geom2d_Curve> c1 = BRep_Tool::CurveOnSurface(edge, forward, f, l);
        const occ::handle<Geom2d_Curve> c2 =
            BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Reversed()), forward, f, l);
        if (c1.IsNull() || c2.IsNull()) {
          why = "an edge has no curve on its piece";
          return {};
        }
        builder.UpdateEdge(edge, moved_curve(c1, f, l), moved_curve(c2, f, l), moved, tolerance);
      } else {
        const occ::handle<Geom2d_Curve> c = BRep_Tool::CurveOnSurface(edge, forward, f, l);
        if (c.IsNull()) {
          why = "an edge has no curve on its piece";
          return {};
        }
        builder.UpdateEdge(edge, moved_curve(c, f, l), moved, tolerance);
      }
      builder.Range(edge, moved, f, l);
      if (!BRep_Tool::Degenerated(edge)) {
        builder.SameParameter(edge, false);
        BRepLib::SameParameter(edge, tolerance);
      }
      // (mitcad#5396) Its continuities with the piece's neighbours kept
      // for the piece on the joined surface.
      carry_continuities(edge, forward, moved);
    }
    for (TopoDS_Iterator w(forward); w.More(); w.Next()) {
      builder.Add(moved, w.Value());
    }
    BRepLib::UpdateTolerances(moved, false);
    moved.Orientation(pieces[i].Orientation());
    out[i] = moved;
  }
  return out;
}

// A face's first name, for the trace.
std::string first_name(const Shape& body, int f) {
  const NameList& names = body.face_names(f);
  return names.empty() ? std::string("(no name)") : names.front();
}

// A face name without its last piece number (`F3:fillet(E{…})#1` ->
// `F3:fillet(E{…})`); the name itself where it has none.
std::string without_piece_number(const std::string& name) {
  const std::size_t hash = name.find_last_of('#');
  if (hash == std::string::npos || hash + 1 >= name.size()) {
    return name;
  }
  for (std::size_t i = hash + 1; i < name.size(); ++i) {
    if (name[i] < '0' || name[i] > '9') {
      return name;
    }
  }
  return name.substr(0, hash);
}

// A face name without its last piece number and without the piece number
// of the edge its operation was made along (`F12:fillet(E{…|…}#1)#0` ->
// `F12:fillet(E{…|…})`; mitcad#5070): a rounding along an edge that an
// earlier operation left in two pieces (a cylinder's seam crossing it) is
// made of a face per piece of the edge, where the bodies the files store
// have one face along the whole edge.
std::string one_face_key(const std::string& name) {
  std::string key = without_piece_number(name);
  if (key.size() < 2 || key.back() != ')') {
    return key;
  }
  std::size_t at = key.size() - 1;
  while (at > 0 && (key[at - 1] == '#' || (key[at - 1] >= '0' && key[at - 1] <= '9'))) {
    --at;
  }
  // (`at` is where the piece numbers before the last `)` start.)
  if (at + 1 < key.size() && at > 0 && key[at - 1] == '}' && key[at] == '#') {
    key.erase(at, key.size() - 1 - at);
  }
  return key;
}

// Whether two faces are pieces of one face an operation made: names that
// differ only in their last piece number, or also in the piece number of
// the edge the operation was made along (one_face_key, mitcad#5070).
bool pieces_of_one_face(const NameList& a, const NameList& b) {
  for (const std::string& x : a) {
    for (const std::string& y : b) {
      if (x != y && one_face_key(x) == one_face_key(y)) {
        return true;
      }
    }
  }
  return false;
}

// Whether two faces are pieces of one rounding face an operation made:
// pieces_of_one_face by a rounding's name (`…:fillet(…)#k`). The join of
// pieces on B-spline surfaces of their own (mitcad#4936) is for roundings
// only: a modelled thread's faces are pieces of one name too, each on a
// piece of its screw surface of its own (thread.cpp), and stay as the
// thread made them (mitcad#5037: the merge after a cut into a threaded rod
// joined them, and the cut on the whole body no longer removed what the
// local cut removes). The name's own operation is the rounding
// (`F9:fillet(…)`), not one of the faces it was made from: a thread cut
// into a rounding's face is named `T:thread(F9:fillet(…))#k` and stays
// apart too (mitcad#5036). Also the pieces of a rounding along pieces of
// one edge (one_face_key, mitcad#5070: a knob's rounding along an edge
// crossed by a cylinder's seam, two halves of 7.26 mm2 on B-spline
// surfaces of their own where the file has one face of 14.52 mm2, which a
// later rounding along that cylinder then also met as two faces). Not
// along pieces of an edge whose rounding's pieces close a ring (`rings`,
// by one_face_key; rounding_rings): a hole's rim that a seam cuts in
// pieces, rounded all round, joined in one face, would not be valid, and
// stays in its pieces as the rounding made them (mitcad#5070, the bundle
// check of 15.12.2026).
bool pieces_of_one_rounding_face(const NameList& a, const NameList& b, const std::set<std::string>* rings = nullptr) {
  const auto rounding_name = [](const std::string& name) {
    const std::size_t colon = name.find(':');
    const std::size_t open = name.find('(');
    return colon != std::string::npos && open != std::string::npos && open > colon &&
           name.compare(colon + 1, open - colon - 1, "fillet") == 0;
  };
  for (const std::string& x : a) {
    if (!rounding_name(x)) {
      continue;
    }
    for (const std::string& y : b) {
      if (x == y) {
        continue;
      }
      if (without_piece_number(x) == without_piece_number(y)) {
        return true;
      }
      const std::string key = one_face_key(x);
      if (key == one_face_key(y) && (rings == nullptr || rings->count(key) == 0)) {
        return true;
      }
    }
  }
  return false;
}

// (mitcad#5070) The one_face_key names of roundings whose pieces close a
// ring: the faces bearing the name, linked by the edges between two of
// them, make a cycle (a hole's rim, cut in pieces by a seam and rounded
// all round; two halves of a ring share two edges).
std::set<std::string> rounding_rings(const Shape& body, const AncestorMap& edge_faces) {
  std::map<std::string, std::map<int, int>> parents; // key -> face -> parent
  std::set<std::string> rings;
  const auto keys_of = [&body](int f) {
    std::set<std::string> keys;
    for (const std::string& name : body.face_names(f)) {
      if (name.find(":fillet(") != std::string::npos) {
        keys.insert(one_face_key(name));
      }
    }
    return keys;
  };
  for (int i = 1; i <= edge_faces.Extent(); ++i) {
    const NCollection_List<TopoDS_Shape>& faces = edge_faces.FindFromIndex(i);
    if (faces.Extent() != 2 || BRep_Tool::Degenerated(TopoDS::Edge(edge_faces.FindKey(i)))) {
      continue;
    }
    const int a = body.face_index(faces.First());
    const int b = body.face_index(faces.Last());
    if (a < 0 || b < 0 || a == b) {
      continue;
    }
    const std::set<std::string> ka = keys_of(a);
    for (const std::string& key : keys_of(b)) {
      if (ka.count(key) == 0 || rings.count(key) != 0) {
        continue;
      }
      std::map<int, int>& parent = parents[key];
      const auto root = [&parent](int f) {
        parent.emplace(f, f);
        while (parent[f] != f) {
          f = parent[f];
        }
        return f;
      };
      const int ra = root(a);
      const int rb = root(b);
      if (ra == rb) {
        rings.insert(key);
      } else {
        parent[ra] = rb;
      }
    }
  }
  return rings;
}

// Half a turn (rad).
constexpr double kHalfTurn = 3.14159265358979323846;

// How far apart two elementary surfaces of one kind lie (in place): the
// largest distance (mm) and the largest angle (rad) among the measures that
// one_elementary_surface compares.
std::pair<double, double> elementary_gap(const BRepAdaptor_Surface& a, const BRepAdaptor_Surface& b) {
  const auto angle = [](const gp_Dir& x, const gp_Dir& y) {
    const double turn = x.Angle(y);
    return std::min(turn, kHalfTurn - turn);
  };
  const auto axis_gap = [&angle](const gp_Ax1& x, const gp_Ax1& y) {
    return std::make_pair(gp_Lin(x).Distance(y.Location()), angle(x.Direction(), y.Direction()));
  };
  switch (a.GetType()) {
  case GeomAbs_Plane: {
    const gp_Pln pa = a.Plane();
    const gp_Pln pb = b.Plane();
    return {pa.Distance(pb.Location()), angle(pa.Axis().Direction(), pb.Axis().Direction())};
  }
  case GeomAbs_Cylinder: {
    const auto gap = axis_gap(a.Cylinder().Axis(), b.Cylinder().Axis());
    return {std::max(gap.first, std::abs(a.Cylinder().Radius() - b.Cylinder().Radius())), gap.second};
  }
  case GeomAbs_Cone: {
    const auto gap = axis_gap(a.Cone().Axis(), b.Cone().Axis());
    return {std::max(gap.first, a.Cone().Apex().Distance(b.Cone().Apex())),
            std::max(gap.second, std::abs(std::abs(a.Cone().SemiAngle()) - std::abs(b.Cone().SemiAngle())))};
  }
  case GeomAbs_Sphere:
    return {std::max(a.Sphere().Location().Distance(b.Sphere().Location()),
                     std::abs(a.Sphere().Radius() - b.Sphere().Radius())),
            0.0};
  case GeomAbs_Torus: {
    const auto gap = axis_gap(a.Torus().Axis(), b.Torus().Axis());
    return {std::max({gap.first, a.Torus().Location().Distance(b.Torus().Location()),
                      std::abs(a.Torus().MajorRadius() - b.Torus().MajorRadius()),
                      std::abs(a.Torus().MinorRadius() - b.Torus().MinorRadius())}),
            gap.second};
  }
  default:
    return {0.0, 0.0};
  }
}

// Under the import's trace (mitcad#4831): why two faces of one kind of
// surface that meet along `edge` are not taken as pieces of one surface.
// Two faces of one elementary kind whose surfaces lie within the import's
// geometric tolerance (0.01 mm, 1e-3 rad) but not within kOneSurface and
// kOneSurfaceAngle; two faces of another kind that are pieces of one face
// an operation made (pieces_of_one_face), or two faces on surfaces of
// revolution that meet smoothly. Nothing for other pairs.
void trace_pair_apart(const Shape& body, int a, int b, const TopoDS_Edge& edge) {
  const TopoDS_Face& fa = body.face(a);
  const TopoDS_Face& fb = body.face(b);
  const BRepAdaptor_Surface sa(fa, false);
  const BRepAdaptor_Surface sb(fb, false);
  const GeomAbs_SurfaceType type = sa.GetType();
  if (type != sb.GetType()) {
    return;
  }
  const std::string na = first_name(body, a);
  const std::string nb = first_name(body, b);
  // (Two planes, mitcad#5727: how far each face lies from the other's
  // plane over its bounds, against kOneSurface, one_plane_over_faces.)
  if (type == GeomAbs_Plane) {
    const double from_a = plane_deviation_over_face(fa, sa, sb.Plane());
    const double from_b = plane_deviation_over_face(fb, sb, sa.Plane());
    if (from_a < 0.01 && from_b < 0.01) {
      std::fprintf(stderr,
                   "geometry: faces on one plane left apart, each face %.3g and %.3g mm off the other's plane over "
                   "its bounds (one plane within %g mm; the planes %.3g rad apart): %s | %s\n",
                   from_a, from_b, kOneSurface, elementary_gap(sa, sb).second, na.c_str(), nb.c_str());
    }
    return;
  }
  if (elementary(type)) {
    const std::pair<double, double> gap = elementary_gap(sa, sb);
    if (gap.first < 0.01 && gap.second < 1.0e-3) {
      std::fprintf(stderr,
                   "geometry: faces on one %s left apart, their surfaces %.3g mm and %.3g rad apart (one surface "
                   "within %g mm and %g rad): %s | %s\n",
                   kind_name(type), gap.first, gap.second, kOneSurface, kOneSurfaceAngle, na.c_str(), nb.c_str());
    }
    return;
  }
  const std::optional<gp_Dir> ma = normal_on_edge(fa, edge);
  const std::optional<gp_Dir> mb = normal_on_edge(fb, edge);
  const double turn = ma && mb ? ma->Angle(*mb) : -1.0;
  const bool one_face = pieces_of_one_face(body.face_names(a), body.face_names(b));
  const bool smooth = turn >= 0.0 && turn < 1.0e-3;
  if (!one_face && !(type == GeomAbs_SurfaceOfRevolution && smooth)) {
    return;
  }
  std::string relation;
  TopLoc_Location la;
  TopLoc_Location lb;
  const occ::handle<Geom_Surface> ga = BRep_Tool::Surface(fa, la);
  const occ::handle<Geom_Surface> gb = BRep_Tool::Surface(fb, lb);
  if (ga == gb && la.IsEqual(lb)) {
    relation = "one surface";
  } else if (type == GeomAbs_SurfaceOfRevolution) {
    const gp_Ax1 xa = sa.AxeOfRevolution();
    const gp_Ax1 xb = sb.AxeOfRevolution();
    char text[160];
    std::snprintf(text, sizeof text, "axes %.3g mm and %.3g rad apart, meridians %s",
                  gp_Lin(xa).Distance(xb.Location()), std::min(xa.Angle(xb), kHalfTurn - xa.Angle(xb)),
                  one_revolution_surface(fa, fb) ? "on one curve" : "not on one curve");
    relation = text;
  } else {
    const occ::handle<Geom_BSplineSurface> ba = occ::down_cast<Geom_BSplineSurface>(ga);
    const occ::handle<Geom_BSplineSurface> bb = occ::down_cast<Geom_BSplineSurface>(gb);
    if (!ba.IsNull() && !bb.IsNull()) {
      // (mitcad#4936: where their v-ends meet, and how closely, with u
      // mapped linearly from the one's range onto the other's; their
      // ranges, knots of u and whether they are rational.)
      const occ::handle<Geom_BSplineSurface> pa = occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(fa));
      const occ::handle<Geom_BSplineSurface> pb = occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(fb));
      double au0 = 0.0, au1 = 0.0, av0 = 0.0, av1 = 0.0, bu0 = 0.0, bu1 = 0.0, bv0 = 0.0, bv1 = 0.0;
      ba->Bounds(au0, au1, av0, av1);
      bb->Bounds(bu0, bu1, bv0, bv1);
      int end_a = -1;
      int end_b = -1;
      int u_same = -1;
      double gap = 1.0e100;
      if (!pa.IsNull() && !pb.IsNull()) {
        for (int ea = 0; ea < 2; ++ea) {
          for (int eb = 0; eb < 2; ++eb) {
            for (int same = 0; same < 2; ++same) {
              double worst = 0.0;
              for (int k = 0; k <= 10; ++k) {
                const double t = 0.1 * k;
                const double ua = au0 + t * (au1 - au0);
                const double ub = same == 1 ? bu0 + t * (bu1 - bu0) : bu1 - t * (bu1 - bu0);
                worst = std::max(worst, pa->Value(ua, ea == 1 ? av1 : av0).Distance(pb->Value(ub, eb == 1 ? bv1 : bv0)));
              }
              if (worst < gap) {
                gap = worst;
                end_a = ea;
                end_b = eb;
                u_same = same;
              }
            }
          }
        }
      }
      char text[480];
      std::snprintf(text, sizeof text,
                    "%s, degrees %d/%d and %d/%d, poles %dx%d and %dx%d; u %.6g..%.6g (%d knots%s) and %.6g..%.6g "
                    "(%d knots%s), v %.6g..%.6g and %.6g..%.6g; v ends %s and %s meet within %.3g mm, u %s",
                    la.IsEqual(lb) && same_surface(ga, gb) ? "copies of one surface" : "other surfaces",
                    ba->UDegree(), ba->VDegree(), bb->UDegree(), bb->VDegree(), ba->NbUPoles(), ba->NbVPoles(),
                    bb->NbUPoles(), bb->NbVPoles(), au0, au1, ba->NbUKnots(),
                    ba->IsURational() || ba->IsVRational() ? ", rational" : "", bu0, bu1, bb->NbUKnots(),
                    bb->IsURational() || bb->IsVRational() ? ", rational" : "", av0, av1, bv0, bv1,
                    end_a == 1 ? "last" : "first", end_b == 1 ? "last" : "first", gap,
                    u_same == 1 ? "the same way" : "the other way");
      relation = text;
    } else {
      relation = "other surfaces";
    }
  }
  GProp_GProps pa;
  GProp_GProps pb;
  BRepGProp::SurfaceProperties(fa, pa);
  BRepGProp::SurfaceProperties(fb, pb);
  std::fprintf(stderr,
               "geometry: two pieces of one %s left apart (%s), areas %.3f and %.3f, %.3g rad between them: "
               "%s | %s\n",
               kind_name(type), relation.c_str(), pa.Mass(), pb.Mass(), turn, na.c_str(), nb.c_str());
}

// The faces of a body on one elementary surface that meet along edges:
// each group's faces and the edges between them (indices).
struct SurfaceGroup {
  std::vector<int> faces;
  std::vector<int> inside;
};

// How far round its surface's period a face on a cylinder, cone, sphere
// or torus runs (radians), and whether it is closed there (has a seam).
std::pair<double, bool> turn_of(const TopoDS_Face& face) {
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  bool seam = false;
  for (TopExp_Explorer x(face, TopAbs_EDGE); x.More() && !seam; x.Next()) {
    seam = BRep_Tool::IsClosed(TopoDS::Edge(x.Current()), face);
  }
  return {u1 - u0, seam};
}

constexpr double kTurn = 6.28318530717958647692;

// Whether a face winds round its surface's axis: a whole turn or more
// without being closed round it, as a turn of a thread's root or crest (a
// face each, which the thread keeps so: detail::split_joined_pieces). A
// face closed round it (its seam) may span more than a turn of parameters
// (a rim and the wall above it joined, their seams at other angles), but
// not two.

bool winds_round(const TopoDS_Face& face) {
  const GeomAbs_SurfaceType type = BRepAdaptor_Surface(face, false).GetType();
  if (type != GeomAbs_Cylinder && type != GeomAbs_Cone && type != GeomAbs_Sphere && type != GeomAbs_Torus) {
    return false;
  }
  const auto [turn, seam] = turn_of(face);
  return turn > (seam ? 2.0 * kTurn : kTurn) - kOneSurfaceAngle;
}

// (mitcad#5070) The names of the two faces a rounding's face was made
// between, by its name `…:fillet(E{A|B}…)…`: A and B, each inside what
// wraps the rounding's name (a copy's `F29:inst1(…)`); none for a name not
// so made.
std::vector<std::string> rounded_face_names(const std::string& name) {
  static const std::string kRounding = ":fillet(E{";
  const std::size_t at = name.find(kRounding);
  if (at == std::string::npos) {
    return {};
  }
  // (What wraps it: the text up to the rounding's feature, `F26`.)
  const std::size_t open = name.find_last_of('(', at);
  const std::string wrapper = open == std::string::npos ? std::string() : name.substr(0, open + 1);
  const auto wraps = static_cast<std::size_t>(std::count(wrapper.begin(), wrapper.end(), '('));
  std::vector<std::string> faces;
  int depth = 0;
  std::size_t start = at + kRounding.size();
  for (std::size_t i = start; i < name.size(); ++i) {
    const char c = name[i];
    if (c == '(' || c == '{' || c == '[') {
      ++depth;
    } else if (depth > 0 && (c == ')' || c == '}' || c == ']')) {
      --depth;
    } else if (depth == 0 && (c == '|' || c == '}')) {
      faces.push_back(wrapper + name.substr(start, i - start) + std::string(wraps, ')'));
      start = i + 1;
      if (c == '}') {
        break;
      }
    }
  }
  if (faces.size() != 2) {
    return {};
  }
  return faces;
}

// (mitcad#5070) Whether one of a face's names is one of `names`, or a piece
// of it (`name#k…`).
bool named_one_of(const NameList& face, const std::vector<std::string>& names) {
  for (const std::string& n : face) {
    for (const std::string& x : names) {
      if (n == x || (n.size() > x.size() && n.compare(0, x.size(), x) == 0 && n[x.size()] == '#')) {
        return true;
      }
    }
  }
  return false;
}

// With `kept` (join_same_surfaces_near) only the groups that hold a face
// not among it; `found`, when given, gets the count of all.
std::vector<SurfaceGroup> same_surface_groups(const Shape& body, const ShapeMap* kept = nullptr,
                                              int* found = nullptr) {
  AncestorMap edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  // (Roundings along pieces of one edge closing a ring, mitcad#5070.)
  const std::set<std::string> rings = rounding_rings(body, edge_faces);
  const auto count = static_cast<std::size_t>(body.face_count());
  std::vector<occ::handle<BRepAdaptor_Surface>> surfaces(count);
  const auto surface_of = [&](int f) -> const BRepAdaptor_Surface& {
    occ::handle<BRepAdaptor_Surface>& s = surfaces[static_cast<std::size_t>(f)];
    if (s.IsNull()) {
      s = new BRepAdaptor_Surface(body.face(f), false);
    }
    return *s;
  };
  // (mitcad#5889) Each planar face's bounds in its plane's parameters,
  // measured once: every edge between two planar faces asks both faces'
  // (plane_deviation_over_bounds), and measuring them goes through all the
  // face's edges. A plate with the outline set of a dense nested drawing
  // raised on it (28 622 faces, its top face round all of the drawing's
  // regions) took 150 s here when each edge measured them anew.
  std::vector<std::optional<Bnd_Box2d>> bounds(count);
  const auto bounds_of = [&](int f) -> const Bnd_Box2d& {
    std::optional<Bnd_Box2d>& b = bounds[static_cast<std::size_t>(f)];
    if (!b) {
      b = uv_bounds(body.face(f));
    }
    return *b;
  };
  std::vector<int> parent(count);
  for (std::size_t i = 0; i < count; ++i) {
    parent[i] = static_cast<int>(i);
  }
  const auto root = [&parent](int f) {
    while (parent[static_cast<std::size_t>(f)] != f) {
      parent[static_cast<std::size_t>(f)] = parent[static_cast<std::size_t>(parent[static_cast<std::size_t>(f)])];
      f = parent[static_cast<std::size_t>(f)];
    }
    return f;
  };
  std::vector<std::pair<int, int>> joints; // edge, one of its faces
  // (mitcad#4542) Two pieces of a rounding (faces named `…:fillet(…)`) on
  // one surface stay apart where, at an end of the edge between them, two
  // other faces meet that do not lie on one surface: there the rounding's
  // contact passes from one face of the body onto another, and the
  // geometry kernel starts a new face of the rounding, as the bodies the
  // files store have it (a rail's end rounded where its contact on the end
  // face runs onto the wall the rail stands on; a later rounding along the
  // pieces then crosses the edge between them too, making two faces where
  // it would make one on the joined face).
  // Only pieces of one rounding feature (a name `…:fillet(…)` with the same
  // feature, the text before its first `:`, on both faces): two roundings
  // of different features that continue one another on one surface are
  // joined as before (mitcad#4317: a rim's rounding made by
  // two features, joined across the stem's wall, is what a later rounding
  // along the stem's walls builds its ends on, as on the file's state).
  std::optional<AncestorMap> vertex_faces;
  const auto rounding_features = [&body](int f) {
    std::vector<std::string> features;
    for (const std::string& name : body.face_names(f)) {
      if (name.find(":fillet(") != std::string::npos) {
        features.push_back(name.substr(0, name.find(':')));
      }
    }
    return features;
  };
  const auto pieces_of_one_rounding = [&rounding_features](int a, int b) {
    const std::vector<std::string> fa = rounding_features(a);
    const std::vector<std::string> fb = rounding_features(b);
    return std::any_of(fa.begin(), fa.end(),
                       [&fb](const std::string& f) { return std::find(fb.begin(), fb.end(), f) != fb.end(); });
  };
  // (mitcad#5334) Not where the contact passes from a face of the body,
  // tangentially, onto a face of the same rounding feature on an
  // elementary surface: the rounding of the face's other edge, which the
  // import builds before this one where the feature rounds its sets of
  // edges in turn. The bodies the files store, the feature made at once,
  // have one face there (a web between two tubes, the tube's rounding
  // along the web's side going on over the rounding of the web's end: two
  // pieces, 0.89 and 3.08 mm2, where the file has one face). Two other
  // faces that meet at an angle, or a B-spline face of the rounding beside
  // them, still keep the pieces apart (the file keeps that piece of 0.37
  // mm2 a face of its own).
  const auto within_the_rounding = [&](const TopoDS_Vertex& vertex, int a, int p, int q) {
    if (!elementary(surface_of(p).GetType()) || !elementary(surface_of(q).GetType()) ||
        (!pieces_of_one_rounding(a, p) && !pieces_of_one_rounding(a, q))) {
      return false;
    }
    const std::optional<gp_Dir> np = normal_at_vertex(body.face(p), vertex);
    const std::optional<gp_Dir> nq = normal_at_vertex(body.face(q), vertex);
    return np && nq && np->Angle(*nq) <= kTangentAtVertex;
  };
  // (mitcad#5070) No change of the contact at `vertex` where, of the two
  // other faces there, `p` is the face the rounding touches (its normal
  // the piece `a`'s there within kTouching) and `q`, which the rounding
  // does not touch there, goes on tangentially along an edge of theirs
  // from one of the faces the rounding was made between (by `a`'s name,
  // rounded_face_names): there the rounding meets the smooth continuation
  // of its own face, not another face of the body. A plate's rounding
  // along a boss's side, ending at the vertex where the boss's earlier
  // corner rounding (a cylinder going on smoothly from that side, at right
  // angles to the plate) stands on the plate: the file has one face of
  // the torus there, 32.64 mm2, which the rule kept in two (31.36 and
  // 1.29). A rail's end rounded where its contact runs onto the wall the
  // rail stands on stays in two (mitcad#4542): that wall does not go on
  // from the rail's faces. `from`, when given, gets the name of the face
  // `q` goes on from.
  constexpr double kTouching = 1.0e-3;
  const auto goes_on_from_rounded_face = [&](int a, int b, int p, int q, const TopoDS_Vertex& vertex,
                                              std::string* from) {
    const std::optional<gp_Dir> na = normal_at_vertex(body.face(a), vertex);
    const std::optional<gp_Dir> np = normal_at_vertex(body.face(p), vertex);
    const std::optional<gp_Dir> nq = normal_at_vertex(body.face(q), vertex);
    if (!na || !np || !nq || na->Angle(*np) > kTouching || na->Angle(*nq) <= kTouching) {
      return false;
    }
    std::vector<std::string> own;
    for (const std::string& name : body.face_names(a)) {
      for (std::string& face : rounded_face_names(name)) {
        own.push_back(std::move(face));
      }
    }
    if (own.empty()) {
      return false;
    }
    const TopoDS_Face& fq = body.face(q);
    for (TopExp_Explorer x(fq, TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
      if (BRep_Tool::Degenerated(edge) || !edge_faces.Contains(edge)) {
        continue;
      }
      for (const TopoDS_Shape& other : edge_faces.FindFromKey(edge)) {
        const int r = body.face_index(other);
        if (r < 0 || r == q || r == p || r == a || r == b || !named_one_of(body.face_names(r), own)) {
          continue;
        }
        const std::optional<gp_Dir> mq = normal_on_edge(fq, edge);
        const std::optional<gp_Dir> mr = normal_on_edge(TopoDS::Face(other), edge);
        if (mq && mr && mq->Angle(*mr) <= kTouching) {
          if (from != nullptr) {
            *from = first_name(body, r);
          }
          return true;
        }
      }
    }
    return false;
  };
  // (mitcad#6284) No change of the contact at `vertex` of the edge between
  // the pieces `a` and `b` where, of the two other faces there, `p` is the
  // face the rounding touches (as above) and `q`, which the rounding meets
  // at an angle there, is the face it runs beside on both pieces: at the
  // edge's other end both pieces have an edge with `q`. The rounding does
  // not pass onto `q` there: it leaves `p`, and `q` comes round its end and
  // cuts it. A handle's groove whose floor is narrower than the ball: the
  // floor's rounding rolls on the floor's rim, the edge with the handle's
  // side, from tip to tip; past the groove's lips the side cuts it on the
  // wall's side too. The file has one face there (13.04 mm2).
  const auto cut_by_the_face_beside = [&](const TopoDS_Edge& edge, int a, int b, int p, int q,
                                           const TopoDS_Vertex& vertex) {
    const TopoDS_Vertex first = TopExp::FirstVertex(edge);
    const TopoDS_Vertex other = first.IsSame(vertex) ? TopExp::LastVertex(edge) : first;
    if (other.IsNull() || other.IsSame(vertex)) {
      return false;
    }
    const std::optional<gp_Dir> na = normal_at_vertex(body.face(a), vertex);
    const std::optional<gp_Dir> np = normal_at_vertex(body.face(p), vertex);
    const std::optional<gp_Dir> nq = normal_at_vertex(body.face(q), vertex);
    if (!na || !np || !nq || na->Angle(*np) > kTouching || na->Angle(*nq) <= kTouching) {
      return false;
    }
    const auto beside_at_the_other_end = [&](int piece) {
      for (TopExp_Explorer x(body.face(piece), TopAbs_EDGE); x.More(); x.Next()) {
        const TopoDS_Edge& e = TopoDS::Edge(x.Current());
        if (BRep_Tool::Degenerated(e) || !edge_faces.Contains(e) ||
            (!TopExp::FirstVertex(e).IsSame(other) && !TopExp::LastVertex(e).IsSame(other))) {
          continue;
        }
        for (const TopoDS_Shape& face : edge_faces.FindFromKey(e)) {
          if (face.IsSame(body.face(q))) {
            return true;
          }
        }
      }
      return false;
    };
    return beside_at_the_other_end(a) && beside_at_the_other_end(b);
  };
  // (`why`, under the import's trace: the two other faces.)
  const auto contact_changes_face = [&](const TopoDS_Edge& edge, int a, int b, std::string* why) {
    if (!vertex_faces) {
      vertex_faces.emplace();
      TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_FACE, *vertex_faces);
    }
    for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
      if (vertex.IsNull() || !vertex_faces->Contains(vertex)) {
        continue;
      }
      std::vector<int> others;
      for (const TopoDS_Shape& face : vertex_faces->FindFromKey(vertex)) {
        const int f = body.face_index(face);
        if (f >= 0 && f != a && f != b && std::find(others.begin(), others.end(), f) == others.end()) {
          others.push_back(f);
        }
      }
      // (Not where the rounding's contact runs on past the vertex, a face
      // only cut short there: contact_runs_on, mitcad#4927.)
      bool runs_on = false;
      bool tested = false;
      for (std::size_t p = 0; p < others.size(); ++p) {
        for (std::size_t q = p + 1; q < others.size(); ++q) {
          const BRepAdaptor_Surface& sp = surface_of(others[p]);
          const BRepAdaptor_Surface& sq = surface_of(others[q]);
          if (!elementary(sp.GetType()) || !one_elementary_surface(sp, sq)) {
            if (within_the_rounding(vertex, a, others[p], others[q])) {
              continue;
            }
            std::string from;
            const bool q_goes_on = goes_on_from_rounded_face(a, b, others[p], others[q], vertex, &from);
            if (q_goes_on || goes_on_from_rounded_face(a, b, others[q], others[p], vertex, &from)) {
              if (import_trace_on()) {
                const int on = q_goes_on ? others[q] : others[p];
                std::fprintf(stderr,
                             "geometry: pieces of one rounding: no change of its contact at a vertex where %s %s "
                             "goes on tangentially from the rounding's own face %s (mitcad#5070): %s | %s\n",
                             kind_name(surface_of(on).GetType()), first_name(body, on).c_str(), from.c_str(),
                             first_name(body, a).c_str(), first_name(body, b).c_str());
              }
              continue;
            }
            const bool cut_by_q = cut_by_the_face_beside(edge, a, b, others[p], others[q], vertex);
            if (cut_by_q || cut_by_the_face_beside(edge, a, b, others[q], others[p], vertex)) {
              if (import_trace_on()) {
                const int by = cut_by_q ? others[q] : others[p];
                std::fprintf(stderr,
                             "geometry: pieces of one rounding: no change of its contact at a vertex where %s %s, "
                             "which it runs beside on both pieces, cuts it (mitcad#6284): %s | %s\n",
                             kind_name(surface_of(by).GetType()), first_name(body, by).c_str(),
                             first_name(body, a).c_str(), first_name(body, b).c_str());
              }
              continue;
            }
            if (!tested) {
              tested = true;
              runs_on = contact_runs_on(edge_faces, edge, body.face(a), body.face(b), vertex, kOneSurface);
              if (runs_on && import_trace_on()) {
                std::fprintf(stderr,
                             "geometry: pieces of one rounding: the contact runs on past a vertex of the edge "
                             "between them: %s | %s\n",
                             first_name(body, a).c_str(), first_name(body, b).c_str());
              }
            }
            if (runs_on) {
              continue;
            }
            if (why != nullptr) {
              // (mitcad#4936: the angle between the two faces' normals at
              // the vertex, and whether they share an edge there.)
              const std::optional<gp_Dir> np = normal_at_vertex(body.face(others[p]), vertex);
              const std::optional<gp_Dir> nq = normal_at_vertex(body.face(others[q]), vertex);
              bool share = false;
              for (TopExp_Explorer x(body.face(others[p]), TopAbs_EDGE); x.More() && !share; x.Next()) {
                for (TopExp_Explorer y(body.face(others[q]), TopAbs_EDGE); y.More() && !share; y.Next()) {
                  share = x.Current().IsSame(y.Current()) &&
                          (TopExp::FirstVertex(TopoDS::Edge(x.Current())).IsSame(vertex) ||
                           TopExp::LastVertex(TopoDS::Edge(x.Current())).IsSame(vertex));
                }
              }
              const std::optional<gp_Dir> na = normal_at_vertex(body.face(a), vertex);
              char angle[200];
              std::snprintf(angle, sizeof angle,
                            " (%.3g rad between their normals at the vertex, %s; the rounding's %.3g and %.3g rad "
                            "from theirs; %zu faces at the vertex)",
                            np && nq ? np->Angle(*nq) : -1.0, share ? "an edge between them" : "no edge between them",
                            na && np ? na->Angle(*np) : -1.0, na && nq ? na->Angle(*nq) : -1.0, others.size() + 2);
              *why = std::string(kind_name(sp.GetType())) + " " + first_name(body, others[p]) + " and " +
                     kind_name(sq.GetType()) + " " + first_name(body, others[q]) + angle;
            }
            return true;
          }
        }
      }
    }
    return false;
  };
  for (int i = 1; i <= edge_faces.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edge_faces.FindKey(i));
    const NCollection_List<TopoDS_Shape>& faces = edge_faces.FindFromIndex(i);
    if (faces.Extent() != 2 || BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const TopoDS_Face& fa = TopoDS::Face(faces.First());
    const TopoDS_Face& fb = TopoDS::Face(faces.Last());
    const int a = body.face_index(fa);
    const int b = body.face_index(fb);
    const int e = body.edge_index(edge);
    if (a < 0 || b < 0 || a == b || e < 0) {
      continue;
    }
    // (Two planes: one where each face lies within kOneSurface of the
    // other's plane over its bounds, one_plane_over_faces, mitcad#5727,
    // each face's bounds kept, bounds_of.)
    const bool plane_pair =
        surface_of(a).GetType() == GeomAbs_Plane && surface_of(b).GetType() == GeomAbs_Plane;
    const bool elementary_pair = plane_pair
                                     ? one_plane_over_faces(bounds_of(a), surface_of(a), bounds_of(b), surface_of(b))
                                     : elementary(surface_of(a).GetType()) &&
                                           one_elementary_surface(surface_of(a), surface_of(b));
    // (mitcad#5840) Sides of two sketch curves (sides_of_two_sketch_curves)
    // one plane by that distance, but with their planes more than
    // kOneSurfaceAngle apart, as the join takes for other surfaces, stay
    // apart: the turn is the file's own, whose bodies keep such sides
    // apart (a plate's walls and the sides of lines beside them, 1.0e-9 to
    // 3.9e-9 rad and up to 1.7e-7 mm apart over the faces, are faces of
    // their own in the file). A side beside a face another operation made
    // (a chamfer's bevel), or two pieces of one curve's side, are judged by
    // the distance alone.
    if (plane_pair && elementary_pair &&
        !surface_of(a).Plane().Axis().Direction().IsParallel(surface_of(b).Plane().Axis().Direction(),
                                                             kOneSurfaceAngle) &&
        sides_of_two_sketch_curves(body.face_names(a), body.face_names(b))) {
      if (import_trace_on() && (kept == nullptr || !kept->Contains(fa) || !kept->Contains(fb))) {
        std::fprintf(stderr,
                     "geometry: sides of two sketch curves on planes %.3g rad apart left apart, each face %.3g and "
                     "%.3g mm off the other's plane over its bounds (mitcad#5840): %s | %s\n",
                     elementary_gap(surface_of(a), surface_of(b)).second,
                     plane_deviation_over_face(fa, surface_of(a), surface_of(b).Plane()),
                     plane_deviation_over_face(fb, surface_of(b), surface_of(a).Plane()), first_name(body, a).c_str(),
                     first_name(body, b).c_str());
      }
      continue;
    }
    // Or pieces of one extruded spline's side, split where adjacent profile
    // regions meet (mitcad#2930: a bar's outline extruded from two regions
    // left its spline side in three faces).
    bool spline_pair = false;
    if (!elementary_pair) {
      const std::optional<SplineExtrusion> sa = spline_extrusion(fa);
      const std::optional<SplineExtrusion> sb = sa ? spline_extrusion(fb) : std::nullopt;
      const bool one_curve = sa && sb && one_sketch_curve(body.face_names(a), body.face_names(b));
      spline_pair = sa && sb && (continues(*sa, *sb, one_curve) || continues(*sb, *sa, one_curve));
      // (Why two spline sides that meet are left apart, under the import's
      // trace.)
      if (sa && sb && !spline_pair && import_trace_on()) {
        const Geom_BSplineCurve& ca = *sa->curve;
        const Geom_BSplineCurve& cb = *sb->curve;
        const auto turn = [](const gp_Vec& u, const gp_Vec& v) {
          return u.Magnitude() < 1.0e-12 || v.Magnitude() < 1.0e-12 ? -1.0 : u.Angle(v);
        };
        std::fprintf(stderr,
                     "geometry: spline sides apart: params %.15g..%.15g and %.15g..%.15g, ends %.3g/%.3g mm, "
                     "degrees %d/%d, rational %d/%d, poles %d/%d, directions %d, turn %.3g/%.3g\n",
                     ca.FirstParameter(), ca.LastParameter(), cb.FirstParameter(), cb.LastParameter(),
                     ca.EndPoint().Distance(cb.StartPoint()), cb.EndPoint().Distance(ca.StartPoint()), ca.Degree(),
                     cb.Degree(), ca.IsRational() ? 1 : 0, cb.IsRational() ? 1 : 0, ca.NbPoles(), cb.NbPoles(),
                     sa->direction.IsEqual(sb->direction, kOneSurfaceAngle) ? 1 : 0,
                     turn(ca.DN(ca.LastParameter(), 1), cb.DN(cb.FirstParameter(), 1)),
                     turn(cb.DN(cb.LastParameter(), 1), ca.DN(ca.FirstParameter(), 1)));
      }
    }
    // Or pieces of one surface of revolution (mitcad#4831: a mirror's copy
    // of a swept arc beside the arc's own sweep).
    const bool revolution_pair = !elementary_pair && !spline_pair &&
                                 surface_of(a).GetType() == GeomAbs_SurfaceOfRevolution &&
                                 surface_of(b).GetType() == GeomAbs_SurfaceOfRevolution &&
                                 one_revolution_surface(fa, fb);
    // Or pieces of one face an operation made on B-spline surfaces of
    // their own that go on from one another along v (mitcad#4936: a
    // rounding's face the geometry kernel made in two pieces where the
    // bodies the files store have one face). Rounding faces only
    // (pieces_of_one_rounding_face, mitcad#5037).
    const bool spline_rounding_pair =
        !elementary_pair && !spline_pair && !revolution_pair &&
        surface_of(a).GetType() == GeomAbs_BSplineSurface && surface_of(b).GetType() == GeomAbs_BSplineSurface &&
        pieces_of_one_rounding_face(body.face_names(a), body.face_names(b), &rings) &&
        (spline_goes_on(spline_in_place(fa), spline_in_place(fb)) ||
         spline_goes_on(spline_in_place(fb), spline_in_place(fa)));
    // (Why two faces that meet stay apart, under the import's trace, where
    // the operation changed one of them, mitcad#4831.)
    const bool tracing =
        import_trace_on() && (kept == nullptr || !kept->Contains(fa) || !kept->Contains(fb));
    // (Why two pieces of one rounding on cylinders or tori that meet along
    // an edge are left apart, under the import's trace, mitcad#4762.)
    const auto rounding_apart = [&](const char* why) {
      const GeomAbs_SurfaceType ta = surface_of(a).GetType();
      if (!import_trace_on() || ta != surface_of(b).GetType() ||
          (ta != GeomAbs_Cylinder && ta != GeomAbs_Torus) || !pieces_of_one_rounding(a, b)) {
        return;
      }
      const gp_Ax1 xa = ta == GeomAbs_Cylinder ? surface_of(a).Cylinder().Axis() : surface_of(a).Torus().Axis();
      const gp_Ax1 xb = ta == GeomAbs_Cylinder ? surface_of(b).Cylinder().Axis() : surface_of(b).Torus().Axis();
      const double ra =
          ta == GeomAbs_Cylinder ? surface_of(a).Cylinder().Radius() : surface_of(a).Torus().MinorRadius();
      const double rb =
          ta == GeomAbs_Cylinder ? surface_of(b).Cylinder().Radius() : surface_of(b).Torus().MinorRadius();
      std::fprintf(stderr,
                   "geometry: rounding pieces apart (%s): %s, axes %.3g rad and %.3g mm apart, radii %.3g mm apart, "
                   "edge of type %d, along %d; %s | %s\n",
                   why, ta == GeomAbs_Cylinder ? "cylinders" : "tori", xa.Direction().Angle(xb.Direction()),
                   gp_Lin(xa).Distance(xb.Location()), std::abs(ra - rb),
                   static_cast<int>(BRepAdaptor_Curve(edge).GetType()), along_the_rounding(edge, surface_of(a)) ? 1 : 0, body.face_names(a).front().c_str(),
                   body.face_names(b).front().c_str());
    };
    if (!elementary_pair && !spline_pair && !revolution_pair && !spline_rounding_pair) {
      if (tracing) {
        trace_pair_apart(body, a, b, edge);
      }
      rounding_apart("not one surface");
      continue;
    }
    // (Facing the same way where they meet: not a fin folded back.)
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    const std::optional<gp_Dir> na = elementary_pair ? normal_at(fa, surface_of(a), middle) : normal_on_edge(fa, edge);
    const std::optional<gp_Dir> nb = elementary_pair ? normal_at(fb, surface_of(b), middle) : normal_on_edge(fb, edge);
    if (!na || !nb || na->Dot(*nb) < 0.5) {
      if (tracing) {
        std::fprintf(stderr, "geometry: faces on one %s left apart, facing other ways where they meet: %s | %s\n",
                     kind_name(surface_of(a).GetType()), first_name(body, a).c_str(), first_name(body, b).c_str());
      }
      rounding_apart("facing apart");
      continue;
    }
    // (mitcad#4927) Pieces of one chamfer that the geometry kernel walked
    // apart and the walked faces' conversion put on one cone stay apart,
    // each named as the chamfer named it (Shape::kept_apart,
    // canonical_walked).
    if (elementary_pair && body.kept_apart(a, b)) {
      if (tracing) {
        std::fprintf(stderr, "geometry: pieces of one chamfer on one %s left apart as the chamfer made them: %s | %s\n",
                     kind_name(surface_of(a).GetType()), first_name(body, a).c_str(), first_name(body, b).c_str());
      }
      continue;
    }
    // (Not where the edge runs along the rounding, a full round's middle
    // line: the faces at its ends close the rounding, mitcad#4762; also
    // the halves of an arm's full round by two chains, whose middle line
    // ends at the arm's corners and the faces at its foot, mitcad#4702.)
    std::string why;
    if (((elementary_pair && pieces_of_one_rounding(a, b) && !along_the_rounding(edge, surface_of(a))) ||
         spline_rounding_pair) &&
        contact_changes_face(edge, a, b, tracing ? &why : nullptr)) {
      if (tracing) {
        std::fprintf(stderr,
                     "geometry: pieces of one rounding on one %s left apart, its contact passing onto another face "
                     "at an end of the edge between them (%s): %s | %s\n",
                     kind_name(surface_of(a).GetType()), why.c_str(), first_name(body, a).c_str(),
                     first_name(body, b).c_str());
      }
      rounding_apart("the contact changes face");
      continue;
    }
    parent[static_cast<std::size_t>(root(a))] = root(b);
    joints.emplace_back(e, a);
  }
  // (Under the import's trace, mitcad#4936: two faces of one rounding
  // feature on one elementary surface, one of them changed, left in other
  // groups: the edges and vertices they share, and the faces of each
  // shared edge.)
  if (import_trace_on()) {
    int told = 0;
    for (int f = 0; f < static_cast<int>(count) && told < 20; ++f) {
      if (kept != nullptr && kept->Contains(body.face(f))) {
        continue;
      }
      if (!elementary(surface_of(f).GetType()) || rounding_features(f).empty()) {
        continue;
      }
      for (int g = 0; g < static_cast<int>(count) && told < 20; ++g) {
        if (g == f || root(g) == root(f) || (g < f && (kept == nullptr || !kept->Contains(body.face(g)))) ||
            surface_of(g).GetType() != surface_of(f).GetType() || !pieces_of_one_rounding(f, g) ||
            !one_elementary_surface(surface_of(f), surface_of(g))) {
          continue;
        }
        ShapeMap edges_f;
        ShapeMap vertices_f;
        TopExp::MapShapes(body.face(f), TopAbs_EDGE, edges_f);
        TopExp::MapShapes(body.face(f), TopAbs_VERTEX, vertices_f);
        std::string shared;
        int vertices = 0;
        for (TopExp_Explorer x(body.face(g), TopAbs_EDGE); x.More(); x.Next()) {
          if (edges_f.Contains(x.Current()) && edge_faces.Contains(x.Current())) {
            shared += " " + std::to_string(edge_faces.FindFromKey(x.Current()).Extent()) + " faces" +
                      (BRep_Tool::Degenerated(TopoDS::Edge(x.Current())) ? " (degenerated)" : "");
          }
        }
        ShapeMap vertices_g;
        TopExp::MapShapes(body.face(g), TopAbs_VERTEX, vertices_g);
        for (int v = 1; v <= vertices_g.Extent(); ++v) {
          vertices += vertices_f.Contains(vertices_g(v)) ? 1 : 0;
        }
        ++told;
        std::fprintf(stderr,
                     "geometry: faces of one rounding on one %s in other groups, sharing edges of%s, %d vertices: "
                     "%s | %s\n",
                     kind_name(surface_of(f).GetType()), shared.empty() ? " none" : shared.c_str(), vertices,
                     first_name(body, f).c_str(), first_name(body, g).c_str());
      }
    }
  }
  std::map<int, SurfaceGroup> by_root;
  for (std::size_t f = 0; f < count; ++f) {
    by_root[root(static_cast<int>(f))].faces.push_back(static_cast<int>(f));
  }
  for (const auto& [e, a] : joints) {
    by_root[root(a)].inside.push_back(e);
  }
  std::vector<SurfaceGroup> groups;
  const auto changed = [&](int f) { return kept == nullptr || !kept->Contains(body.face(f)); };
  int untouched = 0; // (groups traced as left as they were)
  for (auto& entry : by_root) {
    const std::vector<int>& faces = entry.second.faces;
    if (faces.size() < 2 || entry.second.inside.empty()) {
      continue;
    }
    if (found != nullptr) {
      ++*found;
    }
    const bool any_changed = std::any_of(faces.begin(), faces.end(), changed);
    if (any_changed &&
        std::none_of(faces.begin(), faces.end(), [&body](int f) { return winds_round(body.face(f)); })) {
      groups.push_back(std::move(entry.second));
    } else if (!any_changed && faces.size() <= 8 && untouched < 20 && import_trace_on()) {
      // (Under the import's trace, mitcad#4831: a group the operation left
      // as it was, which join_same_surfaces_near does not join.)
      ++untouched;
      std::string names;
      for (const int f : faces) {
        names += (names.empty() ? "" : " | ") + first_name(body, f);
      }
      std::fprintf(stderr, "geometry: %zu faces on one %s left apart, the operation kept them as they were: %s\n",
                   faces.size(), kind_name(surface_of(faces.front()).GetType()), names.c_str());
    }
  }
  return groups;
}

// The parameters of one cylinder, cone, sphere or torus as those of another
// of the same points (one_elementary_surface): u' = a u + b, v' = c v + d,
// a and c each 1 or -1 (an axis or a frame the other way round).
struct ParameterMap {
  double a = 1.0;
  double b = 0.0;
  double c = 1.0;
  double d = 0.0;

  gp_Pnt2d operator()(const gp_Pnt2d& p) const { return gp_Pnt2d(a * p.X() + b, c * p.Y() + d); }

  // A curve on the first surface as the same curve on the second.
  occ::handle<Geom2d_Curve> moved(const occ::handle<Geom2d_Curve>& curve) const {
    const occ::handle<Geom2d_Curve> copy = occ::down_cast<Geom2d_Curve>(curve->Copy());
    gp_Trsf2d turn;
    if (a < 0.0 && c < 0.0) {
      turn.SetRotation(gp::Origin2d(), kTurn / 2.0);
    } else if (a < 0.0) {
      turn.SetMirror(gp::OY2d());
    } else if (c < 0.0) {
      turn.SetMirror(gp::OX2d());
    }
    copy->Transform(turn);
    copy->Translate(gp_Vec2d(b, d));
    return copy;
  }
};

// The map of `from`'s parameters onto `to`'s, measured about the
// parameters `at` on `from`; none where the surfaces' parameters do not
// run along each other there.
std::optional<ParameterMap> parameter_map(const BRepAdaptor_Surface& from, const BRepAdaptor_Surface& to,
                                          const gp_Pnt2d& at) {
  constexpr double kStep = 1.0e-3;
  // (A period of 0 for a parameter that is not periodic. The periods are
  // whole turns but for the meridian of a surface of revolution, which has
  // its curve's, mitcad#4831.)
  const auto wrapped = [](double delta, double period) {
    if (period > 0.0) {
      delta -= period * std::round(delta / period);
    }
    return delta;
  };
  const double u_periodic = to.IsUPeriodic() ? to.UPeriod() : 0.0;
  const double v_periodic = to.IsVPeriodic() ? to.VPeriod() : 0.0;
  const gp_Pnt2d p0 = parameters_on(to, from.Value(at.X(), at.Y()));
  const gp_Pnt2d pu = parameters_on(to, from.Value(at.X() + kStep, at.Y()));
  const gp_Pnt2d pv = parameters_on(to, from.Value(at.X(), at.Y() + kStep));
  const double uu = wrapped(pu.X() - p0.X(), u_periodic) / kStep;
  const double vu = wrapped(pu.Y() - p0.Y(), v_periodic) / kStep;
  const double uv = wrapped(pv.X() - p0.X(), u_periodic) / kStep;
  const double vv = wrapped(pv.Y() - p0.Y(), v_periodic) / kStep;
  if (std::abs(std::abs(uu) - 1.0) > 1.0e-4 || std::abs(std::abs(vv) - 1.0) > 1.0e-4 || std::abs(vu) > 1.0e-4 ||
      std::abs(uv) > 1.0e-4) {
    return std::nullopt;
  }
  ParameterMap map;
  map.a = uu > 0.0 ? 1.0 : -1.0;
  map.c = vv > 0.0 ? 1.0 : -1.0;
  map.b = p0.X() - map.a * at.X();
  map.d = p0.Y() - map.c * at.Y();
  return map;
}

// How far (mm) an edge's curve placed on the reference's surface may lie
// from the curve the edge already has there, at least (on_reference_surface;
// more for an edge of a larger tolerance).
constexpr double kPlacedOnReference = 1.0e-5;

// Whether two points of a surface's parameters, of one edge's two curves on
// it, lie a period or more apart in a parameter the surface is periodic in
// (half a period or more: the curves of an edge not closed on the surface
// otherwise agree within its tolerance).
bool a_period_apart(const BRepAdaptor_Surface& surface, const gp_Pnt2d& p, const gp_Pnt2d& q) {
  return (surface.IsUPeriodic() && std::abs(p.X() - q.X()) > 0.5 * surface.UPeriod()) ||
         (surface.IsVPeriodic() && std::abs(p.Y() - q.Y()) > 0.5 * surface.VPeriod());
}

// `piece` (a face of a group, on a cylinder, cone, sphere or torus of the
// reference's, one_elementary_surface, or on its surface of revolution,
// one_revolution_surface) on the reference's own surface: its
// edges' curves on it moved onto that surface (the edges it shares with a
// face already there, `reference` or a piece moved before, keep the curve
// they have there, and set its periods), the face facing as it did. OCCT's
// merge then takes the pieces as faces of one surface; its own move of a
// face's curves onto another frame's surface knows only cylinders (the
// periods of a torus's other parameter, the length along a cone's side).
// Null where the piece cannot be moved.
TopoDS_Face on_reference_surface(const TopoDS_Face& piece, const TopoDS_Face& reference) {
  const TopoDS_Face forward = TopoDS::Face(piece.Oriented(TopAbs_FORWARD));
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(reference, location);
  const BRepAdaptor_Surface from(forward, false);
  const BRepAdaptor_Surface to(reference, false);
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(forward, u0, u1, v0, v1);
  gp_Pnt2d at(0.5 * (u0 + u1), 0.5 * (v0 + v1));
  if (from.GetType() == GeomAbs_Sphere) {
    at.SetY(0.5 * at.Y()); // (away from a pole)
  }
  std::optional<ParameterMap> map = parameter_map(from, to, at);
  if (!map) {
    if (import_trace_on()) {
      std::fprintf(stderr, "geometry: a piece on one surface not placed on the first piece's: their parameters "
                           "do not run along each other\n");
    }
    return TopoDS_Face();
  }
  // (The periods from an edge already on the reference's surface.)
  bool aligned = false;
  for (TopExp_Explorer x(forward, TopAbs_EDGE); x.More() && !aligned; x.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
    double f = 0.0, l = 0.0, g = 0.0, h = 0.0;
    if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, forward)) {
      continue;
    }
    const occ::handle<Geom2d_Curve> there = BRep_Tool::CurveOnSurface(edge, reference, f, l);
    const occ::handle<Geom2d_Curve> here = BRep_Tool::CurveOnSurface(edge, forward, g, h);
    if (there.IsNull() || here.IsNull()) {
      continue;
    }
    const gp_Pnt2d want = there->Value(0.5 * (f + l));
    const gp_Pnt2d got = (*map)(here->Value(0.5 * (g + h)));
    double du = want.X() - got.X();
    double dv = want.Y() - got.Y();
    if (to.IsUPeriodic()) {
      const double shift = to.UPeriod() * std::round(du / to.UPeriod());
      map->b += shift;
      du -= shift;
    }
    if (to.IsVPeriodic()) {
      const double shift = to.VPeriod() * std::round(dv / to.VPeriod());
      map->d += shift;
      dv -= shift;
    }
    // The two curves of the edge agree on the reference's surface within
    // the edge's tolerance (mitcad#4850): each lies within it of the edge,
    // so they may be twice that apart, also along the edge where their
    // parameters run a little differently (a rounding's edges, the middle
    // line of a full round shared by its two quarter cylinders), not within
    // a fixed 1e-5 of the parameters, which left such a piece on its own
    // surface for OCCT's merge to move: where the reference's seam runs
    // along that edge, the merge gave the edge a second curve a period
    // from the first, made it a seam, and built a face over two separate
    // spans of the surface, which the checker refused.
    const double within = std::max(kPlacedOnReference, 2.0 * BRep_Tool::Tolerance(edge) + kOneSurface);
    const gp_Pnt2d placed(want.X() - du, want.Y() - dv);
    const double apart = to.Value(want.X(), want.Y()).Distance(to.Value(placed.X(), placed.Y()));
    if (apart > within) {
      // (Why, under the import's trace.)
      if (import_trace_on()) {
        std::fprintf(stderr,
                     "geometry: a piece on one surface not placed on the first piece's: the curves of the line "
                     "between them lie %.3g mm apart, more than %.3g mm\n",
                     apart, within);
      }
      return TopoDS_Face();
    }
    aligned = true;
  }
  if (!aligned) {
    if (import_trace_on()) {
      std::fprintf(stderr, "geometry: a piece on one surface not placed on the first piece's: no edge of it has a "
                           "curve on the first piece's surface\n");
    }
    return TopoDS_Face();
  }
  // Facing as it did: where the reference's surface faces the other way,
  // the face holds its wires the other way round.
  gp_Pnt point;
  gp_Vec du, dv, tu, tv;
  from.D1(at.X(), at.Y(), point, du, dv);
  const gp_Pnt2d mapped = (*map)(at);
  to.D1(mapped.X(), mapped.Y(), point, tu, tv);
  const bool flip = du.Crossed(dv).Dot(tu.Crossed(tv)) < 0.0;
  BRep_Builder builder;
  TopoDS_Face moved;
  builder.MakeFace(moved, surface, location, BRep_Tool::Tolerance(forward));
  ShapeMap done;
  for (TopExp_Explorer x(forward, TopAbs_EDGE); x.More(); x.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(x.Current().Oriented(TopAbs_FORWARD));
    const int known = done.Extent();
    if (done.Add(edge) <= known) {
      continue;
    }
    double f = 0.0, l = 0.0;
    const double tolerance = BRep_Tool::Tolerance(edge);
    if (BRep_Tool::IsClosed(edge, forward)) {
      const occ::handle<Geom2d_Curve> c1 = BRep_Tool::CurveOnSurface(edge, forward, f, l);
      const occ::handle<Geom2d_Curve> c2 =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Reversed()), forward, f, l);
      if (c1.IsNull() || c2.IsNull()) {
        return TopoDS_Face();
      }
      const occ::handle<Geom2d_Curve> m1 = map->moved(c1);
      const occ::handle<Geom2d_Curve> m2 = map->moved(c2);
      if (flip) {
        builder.UpdateEdge(edge, m2, m1, moved, tolerance);
      } else {
        builder.UpdateEdge(edge, m1, m2, moved, tolerance);
      }
    } else {
      const occ::handle<Geom2d_Curve> c = BRep_Tool::CurveOnSurface(edge, forward, f, l);
      if (c.IsNull()) {
        return TopoDS_Face();
      }
      const occ::handle<Geom2d_Curve> m = map->moved(c);
      double g = 0.0, h = 0.0;
      const occ::handle<Geom2d_Curve> there = BRep_Tool::CurveOnSurface(edge, reference, g, h);
      if (!there.IsNull()) {
        // On the reference's surface already: the same curve, or a period
        // away where the pieces close round the surface, which makes the
        // edge a seam (its curve there for the way the face it came with
        // takes it, the new one for the way this one does). The same curve
        // where it is not a period away: within the edge's tolerance, as
        // the alignment above (mitcad#4850; a curve 1e-5 off was taken for
        // a seam with two curves next to each other).
        if (!a_period_apart(to, there->Value(0.5 * (g + h)), m->Value(0.5 * (f + l)))) {
          continue;
        }
        TopAbs_Orientation here = TopAbs_FORWARD;
        for (TopExp_Explorer y(forward, TopAbs_EDGE); y.More(); y.Next()) {
          if (y.Current().IsSame(edge)) {
            here = y.Current().Orientation();
          }
        }
        if (flip) {
          here = TopAbs::Reverse(here);
        }
        if (here == TopAbs_FORWARD) {
          builder.UpdateEdge(edge, m, there, moved, tolerance);
        } else {
          builder.UpdateEdge(edge, there, m, moved, tolerance);
        }
      } else {
        builder.UpdateEdge(edge, m, moved, tolerance);
      }
    }
    builder.Range(edge, moved, f, l);
    if (!BRep_Tool::Degenerated(edge)) {
      // (Its tolerance to the curve's distance from the reference's
      // surface: within kOneSurface.)
      builder.SameParameter(edge, false);
      BRepLib::SameParameter(edge, tolerance);
    }
  }
  for (TopoDS_Iterator w(forward); w.More(); w.Next()) {
    builder.Add(moved, flip ? w.Value().Reversed() : w.Value());
  }
  // (Its vertices within their edges' new tolerances.)
  BRepLib::UpdateTolerances(moved, false);
  const TopAbs_Orientation orientation = piece.Orientation();
  moved.Orientation(flip ? TopAbs::Reverse(orientation) : orientation);
  return moved;
}

// The pieces of the groups `chosen` of `body` (a copy) on their group's
// first piece's surface (on_reference_surface), each moved after a piece
// it shares an edge with; planes as they are (OCCT's merge puts coplanar
// faces on one plane itself), and a piece that cannot be moved.
// The piece (on its surface as placed) with the curves of its edges on that
// surface moved `delta` along u, one period: the same face. An edge it
// meets another piece along on the surface's seam (its two curves there, one
// a period from the other) keeps one curve where the moved one lands on the
// other's; an edge `done` already moved (shared with a piece moved before)
// is not moved twice. Null where an edge has no curve on the surface.
// With `onto` (the piece's surface turned about its axis, mitcad#5207) the
// moved curves are put on that surface instead, in the same location.
TopoDS_Face moved_along_period(const TopoDS_Face& piece, double delta, ShapeMap& done,
                               const occ::handle<Geom_Surface>& onto = nullptr) {
  const TopoDS_Face forward = TopoDS::Face(piece.Oriented(TopAbs_FORWARD));
  TopLoc_Location location;
  const occ::handle<Geom_Surface> own = BRep_Tool::Surface(forward, location);
  const occ::handle<Geom_Surface> surface = onto.IsNull() ? own : onto;
  gp_Trsf2d shift;
  shift.SetTranslation(gp_Vec2d(delta, 0.0));
  BRep_Builder builder;
  TopoDS_Face moved;
  builder.MakeFace(moved, surface, location, BRep_Tool::Tolerance(forward));
  for (TopExp_Explorer x(forward, TopAbs_EDGE); x.More(); x.Next()) {
    const TopoDS_Edge used = TopoDS::Edge(x.Current());
    const TopoDS_Edge edge = TopoDS::Edge(used.Oriented(TopAbs_FORWARD));
    const double tolerance = BRep_Tool::Tolerance(edge);
    double f = 0.0;
    double l = 0.0;
    const occ::handle<Geom2d_Curve> mine = BRep_Tool::CurveOnSurface(used, forward, f, l);
    if (mine.IsNull()) {
      return TopoDS_Face();
    }
    if (BRep_Tool::IsClosed(edge, forward)) {
      // (Its other curve: the other piece's, or this piece's own where the
      // edge runs along a seam inside it.)
      double g = 0.0;
      double h = 0.0;
      const occ::handle<Geom2d_Curve> theirs =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(used.Reversed()), forward, g, h);
      if (theirs.IsNull()) {
        return TopoDS_Face();
      }
      const occ::handle<Geom2d_Curve> m = occ::down_cast<Geom2d_Curve>(mine->Transformed(shift));
      const double mid = 0.5 * (f + l);
      if (m->Value(mid).Distance(theirs->Value(mid)) < 1.0e-9) {
        builder.UpdateEdge(edge, m, surface, location, tolerance);
      } else {
        // Both curves its own: both moved.
        const occ::handle<Geom2d_Curve> t = occ::down_cast<Geom2d_Curve>(theirs->Transformed(shift));
        if (used.Orientation() == TopAbs_FORWARD) {
          builder.UpdateEdge(edge, m, t, surface, location, tolerance);
        } else {
          builder.UpdateEdge(edge, t, m, surface, location, tolerance);
        }
      }
      done.Add(edge);
    } else if (!done.Contains(edge)) {
      builder.UpdateEdge(edge, occ::down_cast<Geom2d_Curve>(mine->Transformed(shift)), surface, location,
                         tolerance);
      done.Add(edge);
    }
    builder.Range(edge, surface, location, f, l);
  }
  for (TopoDS_Iterator w(forward); w.More(); w.Next()) {
    builder.Add(moved, w.Value());
  }
  moved.Orientation(piece.Orientation());
  return moved;
}

// How near the seam of a cylinder or a cone (radians) the area its pieces
// cover together may end before seam_into_gap turns the seam away from it.
constexpr double kSeamTouch = 1.0e-3;

// `surface` (a cylinder or a cone, in its own coordinates) turned about its
// axis so that its parameter u = 0 lies where `angle` is now: the same
// surface, each point's u less `angle`, v as it was. Null on other
// surfaces.
occ::handle<Geom_Surface> turned_about_axis(const occ::handle<Geom_Surface>& surface, double angle) {
  const auto turned_frame = [angle](const gp_Ax3& frame) {
    const gp_Dir x = frame.XDirection();
    const gp_Dir y = frame.YDirection();
    const gp_Vec turned_x = gp_Vec(x) * std::cos(angle) + gp_Vec(y) * std::sin(angle);
    gp_Ax3 out(frame.Location(), frame.Direction(), gp_Dir(turned_x));
    if (!frame.Direct()) {
      out.YReverse();
    }
    return out;
  };
  if (const occ::handle<Geom_CylindricalSurface> cylinder = occ::down_cast<Geom_CylindricalSurface>(surface);
      !cylinder.IsNull()) {
    return new Geom_CylindricalSurface(turned_frame(cylinder->Position()), cylinder->Radius());
  }
  if (const occ::handle<Geom_ConicalSurface> cone = occ::down_cast<Geom_ConicalSurface>(surface); !cone.IsNull()) {
    return new Geom_ConicalSurface(turned_frame(cone->Position()), cone->SemiAngle(), cone->RefRadius());
  }
  return nullptr;
}

// (mitcad#5207) The pieces `now` of a group on one cylinder or cone (as
// across_the_seam placed them, covering u from `lower` to `upper` together,
// `gap` the angle round the axis none covers) put on their surface turned
// so that its seam lies in the middle of that gap, where the area they
// cover together ends on the seam or within kSeamTouch of it. Joined there,
// the face's edge along the seam line, or a piece's edge a few micrometres
// from it (a wall Join put on a band whose arc a projection trimmed 10 µm
// short of the seam), had its curve on the surface taken a period away
// later and the face's mesh spanned the gap: the view showed the wall
// dented across its chord. Groups whose pieces have an edge on the seam of
// their own (two curves there) stay as they are.
void seam_into_gap(const Shape& body, const SurfaceGroup& group, const occ::handle<BRepTools_ReShape>& reshape,
                   const std::vector<TopoDS_Face>& now, double lower, double upper, double gap) {
  if (now.empty() || gap <= 4.0 * kSeamTouch) {
    return;
  }
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(now.front(), location);
  const BRepAdaptor_Surface adaptor(now.front(), false);
  if (!adaptor.IsUPeriodic() ||
      (adaptor.GetType() != GeomAbs_Cylinder && adaptor.GetType() != GeomAbs_Cone)) {
    return;
  }
  const double period = adaptor.UPeriod();
  const auto off_seam = [period](double u) { return std::abs(u - period * std::round(u / period)); };
  if (off_seam(lower) > kSeamTouch && off_seam(upper) > kSeamTouch) {
    return;
  }
  for (const TopoDS_Face& face : now) {
    TopLoc_Location l;
    if (BRep_Tool::Surface(face, l) != surface || !l.IsEqual(location)) {
      return;
    }
    for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
      if (BRep_Tool::IsClosed(TopoDS::Edge(x.Current()), face)) {
        return;
      }
    }
  }
  const double middle = upper + 0.5 * gap;
  const occ::handle<Geom_Surface> turned = turned_about_axis(surface, middle);
  if (turned.IsNull()) {
    return;
  }
  // Each point's u less `middle`, a period on: the pieces from gap / 2 to
  // the period less gap / 2.
  const double delta = period - middle;
  std::vector<TopoDS_Face> moved;
  ShapeMap done;
  for (const TopoDS_Face& face : now) {
    const TopoDS_Face on_turned = moved_along_period(face, delta, done, turned);
    if (on_turned.IsNull()) {
      return;
    }
    moved.push_back(on_turned);
  }
  for (std::size_t i = 0; i < moved.size(); ++i) {
    reshape->Replace(body.face(group.faces[i]), moved[i]);
  }
}

// For the import's trace (mitcad#4850): each piece of a group on a surface
// closed round in u as it stands in `reshape`, its span of u and v, whether
// it is on the first piece's surface, and the point at its middle; then
// where the first piece's seam (u 0) runs at the first piece's middle v.
std::string placed_spans(const Shape& body, const SurfaceGroup& group, const occ::handle<BRepTools_ReShape>& reshape) {
  std::string text;
  TopLoc_Location l0;
  occ::handle<Geom_Surface> s0;
  double seam_v = 0.0;
  for (std::size_t k = 0; k < group.faces.size(); ++k) {
    const TopoDS_Shape value = reshape->Value(body.face(group.faces[k]));
    const TopoDS_Face face = TopoDS::Face(value.IsNull() ? body.face(group.faces[k]) : value);
    TopLoc_Location l;
    const occ::handle<Geom_Surface> s = BRep_Tool::Surface(face, l);
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    if (k == 0) {
      s0 = s;
      l0 = l;
      seam_v = 0.5 * (v0 + v1);
    }
    const gp_Pnt middle = BRepAdaptor_Surface(face, false).Value(0.5 * (u0 + u1), 0.5 * (v0 + v1));
    // (The span of u of its edges that stay, the edges between the pieces
    // left out, each sampled at five points: the span OCCT's merge takes for
    // the face when it looks for a new origin of u.)
    double b0 = RealLast();
    double b1 = RealFirst();
    for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
      const bool between = std::any_of(group.inside.begin(), group.inside.end(),
                                       [&](int e) { return body.edge(e).IsSame(x.Current()); });
      double f = 0.0, g = 0.0;
      const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(TopoDS::Edge(x.Current()), face, f, g);
      if (between || curve.IsNull()) {
        continue;
      }
      for (int i = 0; i <= 4; ++i) {
        const double u = curve->Value(f + i * (g - f) / 4.0).X();
        b0 = std::min(b0, u);
        b1 = std::max(b1, u);
      }
    }
    char line[320];
    std::snprintf(line, sizeof line,
                  "%s u %.9g to %.9g (its edges that stay %.17g to %.17g), v %.6g to %.6g%s, at (%.6g, %.6g, %.6g)",
                  k == 0 ? "" : "; ", u0, u1, b0, b1, v0, v1, s == s0 && l.IsEqual(l0) ? "" : " (own surface)",
                  middle.X(), middle.Y(), middle.Z());
    text += line;
  }
  if (!s0.IsNull()) {
    const gp_Pnt seam = s0->Value(0.0, seam_v).Transformed(l0.Transformation());
    char line[128];
    std::snprintf(line, sizeof line, "; the first's u 0 at (%.6g, %.6g, %.6g)", seam.X(), seam.Y(), seam.Z());
    text += line;
  }
  return text;
}

// The pieces of a group on a surface closed round in u (a cylinder's, a
// cone's, a torus's), placed on one surface, that do not go all the way
// round together but cross the surface's seam: those before the widest
// span of u no piece covers moved a period on, so that the pieces lie in
// one span of u. Two pieces that meet on the seam (one ends at the period,
// the next starts at 0) then meet at one u, along an edge the merge removes
// as any other; on the seam, their edge has a curve for each of them, which
// the merge keeps as a seam and leaves the pieces apart (mitcad#2930: a
// hole's wall cut open on one side, and a revolution's torus, each in two
// faces where the file has one).
void across_the_seam(const Shape& body, const SurfaceGroup& group, const occ::handle<BRepTools_ReShape>& reshape) {
  if (group.faces.size() < 2) {
    return;
  }
  std::vector<TopoDS_Face> now;
  for (const int f : group.faces) {
    const TopoDS_Shape value = reshape->Value(body.face(f));
    now.push_back(TopoDS::Face(value.IsNull() ? body.face(f) : value));
  }
  TopLoc_Location l0;
  const occ::handle<Geom_Surface> s0 = BRep_Tool::Surface(now.front(), l0);
  const BRepAdaptor_Surface adaptor(now.front(), false);
  if (!adaptor.IsUPeriodic()) {
    return;
  }
  const double period = adaptor.UPeriod();
  // Each piece's span of u, its start in [0, period).
  std::vector<std::pair<double, double>> spans;
  for (const TopoDS_Face& face : now) {
    TopLoc_Location l;
    if (BRep_Tool::Surface(face, l) != s0 || !l.IsEqual(l0)) {
      return;
    }
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    if (u1 - u0 > period - kOneSurfaceAngle) {
      return;
    }
    const double start = u0 - period * std::floor(u0 / period + kOneSurfaceAngle);
    spans.emplace_back(start, start + (u1 - u0));
  }
  std::vector<std::size_t> order(spans.size());
  for (std::size_t i = 0; i < order.size(); ++i) {
    order[i] = i;
  }
  std::sort(order.begin(), order.end(), [&](std::size_t a, std::size_t b) { return spans[a].first < spans[b].first; });
  // The widest span no piece covers, after the k-th piece in order (the
  // last: round past the period to the first).
  std::size_t after = order.size() - 1;
  double reach = spans[order.front()].first;
  double widest = -1.0;
  for (std::size_t k = 0; k < order.size(); ++k) {
    reach = std::max(reach, spans[order[k]].second);
    const double next = k + 1 < order.size() ? spans[order[k + 1]].first : spans[order.front()].first + period;
    if (next - reach > widest) {
      widest = next - reach;
      after = k;
    }
  }
  if (widest <= kOneSurfaceAngle) {
    // (Covered all the way round: closed pieces are another case.)
    return;
  }
  // Each piece from its start in the span that begins after the gap.
  ShapeMap done;
  double lower = 0.0;
  double upper = 0.0;
  for (std::size_t k = 0; k < order.size(); ++k) {
    const std::size_t i = order[k];
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(now[i], u0, u1, v0, v1);
    const double target = spans[i].first + (k <= after && after + 1 < order.size() ? period : 0.0);
    lower = k == 0 ? target : std::min(lower, target);
    upper = k == 0 ? target + (u1 - u0) : std::max(upper, target + (u1 - u0));
    const double delta = target - u0;
    if (std::abs(delta) < kOneSurfaceAngle) {
      continue;
    }
    const TopoDS_Face moved = moved_along_period(now[i], delta, done);
    if (moved.IsNull()) {
      return;
    }
    reshape->Replace(body.face(group.faces[i]), moved);
    now[i] = moved;
  }
  seam_into_gap(body, group, reshape, now, lower, upper, widest);
}

// (mitcad#5044) The pieces of a group on a surface closed round in u or v
// (a cylinder's, a cone's, a sphere's, a torus's, a revolution's), placed
// on one surface: the curves of their edges on it moved by whole periods,
// so that each piece's wires run on from edge to edge in the surface's
// parameters and two pieces that meet along an edge have one curve for it.
// The geometry kernel can leave a piece with some of its edges' curves a
// period from the others (a rounding's quarter cylinder whose wire jumps a
// turn: the merge then joined it into a wire that did not close), and two
// pieces of one surface can each have their own curve for the edge between
// them, a period apart (a pattern copy's strip in a notch of the face it
// cuts into, a band of an extrusion beside a cylinder closed round): the
// merge takes such an edge for the surface's seam and keeps it, leaving
// the pieces apart where the stored bodies have one face. across_the_seam
// does this for pieces that lie in less than a turn together; this also
// takes pieces of which one is closed round its surface or spans a turn.
// The curves move by whole periods only (the same points, the edges' 3D
// curves as they were); a piece with a seam of its own (closed round its
// surface) stays where it is, else the largest run of edges that already
// go on from one another, and nothing changes where all do. Left as they are where an edge of a piece is also on a face of that
// surface outside the group with the same curve (moving it would move
// that face's too).
void periods_aligned(const Shape& body, const SurfaceGroup& group, const occ::handle<BRepTools_ReShape>& reshape) {
  if (group.faces.size() < 2) {
    return;
  }
  std::vector<TopoDS_Face> now;
  for (const int f : group.faces) {
    const TopoDS_Shape value = reshape->Value(body.face(f));
    now.push_back(TopoDS::Face(value.IsNull() ? body.face(f) : value));
  }
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(now.front(), location);
  if (surface.IsNull()) {
    return;
  }
  const BRepAdaptor_Surface adaptor(now.front(), false);
  const double pu = adaptor.IsUPeriodic() ? adaptor.UPeriod() : 0.0;
  const double pv = adaptor.IsVPeriodic() ? adaptor.VPeriod() : 0.0;
  if (pu <= 0.0 && pv <= 0.0) {
    return;
  }
  for (const TopoDS_Face& face : now) {
    TopLoc_Location l;
    if (BRep_Tool::Surface(face, l) != surface || !l.IsEqual(location)) {
      return;
    }
  }
  // Each use of an edge by a piece, in its wires' order: its curve there
  // and where it starts and ends as the wire runs.
  struct Use {
    std::size_t piece = 0;
    TopoDS_Edge edge;
    occ::handle<Geom2d_Curve> curve;
    double first = 0.0;
    double last = 0.0;
    gp_Pnt2d start;
    gp_Pnt2d end;
  };
  std::vector<Use> uses;
  // (Two uses whose curves are to meet: `b`'s moved by (ku, kv) periods
  // from `a`'s move.)
  struct Link {
    std::size_t a = 0;
    std::size_t b = 0;
    int ku = 0;
    int kv = 0;
  };
  std::vector<Link> links;
  // (How near, in the parameters, two ends are to meet: well within a
  // vertex's tolerance on surfaces of the sizes a body has.)
  constexpr double kMeet = 1.0e-4;
  const auto whole = [&](double delta, double period, int& k) {
    if (period <= 0.0) {
      k = 0;
      return std::abs(delta) < kMeet;
    }
    k = static_cast<int>(std::lround(delta / period));
    return std::abs(delta - k * period) < kMeet;
  };
  const auto link = [&](std::size_t a, std::size_t b, const gp_Pnt2d& at_a, const gp_Pnt2d& at_b) {
    int ku = 0;
    int kv = 0;
    if (whole(at_a.X() - at_b.X(), pu, ku) && whole(at_a.Y() - at_b.Y(), pv, kv)) {
      links.push_back({a, b, ku, kv});
    }
  };
  for (std::size_t p = 0; p < now.size(); ++p) {
    const TopoDS_Face forward = TopoDS::Face(now[p].Oriented(TopAbs_FORWARD));
    for (TopoDS_Iterator w(forward); w.More(); w.Next()) {
      if (w.Value().ShapeType() != TopAbs_WIRE) {
        continue;
      }
      const std::size_t begin = uses.size();
      for (BRepTools_WireExplorer x(TopoDS::Wire(w.Value()), forward); x.More(); x.Next()) {
        Use use;
        use.piece = p;
        use.edge = TopoDS::Edge(x.Current().Oriented(x.Orientation()));
        use.curve = BRep_Tool::CurveOnSurface(use.edge, forward, use.first, use.last);
        if (use.curve.IsNull()) {
          return;
        }
        const bool reversed = use.edge.Orientation() == TopAbs_REVERSED;
        use.start = use.curve->Value(reversed ? use.last : use.first);
        use.end = use.curve->Value(reversed ? use.first : use.last);
        uses.push_back(use);
      }
      const std::size_t count = uses.size() - begin;
      for (std::size_t i = 0; count > 1 && i < count; ++i) {
        const std::size_t a = begin + i;
        const std::size_t b = begin + (i + 1) % count;
        link(a, b, uses[a].end, uses[b].start);
      }
      // (An edge the explorer passed by, as an edge whose ends are one
      // vertex can be where other edges meet: after a use that ends where
      // it starts.)
      for (TopoDS_Iterator e(w.Value()); e.More(); e.Next()) {
        const TopoDS_Edge edge = TopoDS::Edge(e.Value());
        bool visited = false;
        for (std::size_t i = begin; i < begin + count && !visited; ++i) {
          visited = uses[i].edge.IsEqual(edge);
        }
        if (visited) {
          continue;
        }
        Use use;
        use.piece = p;
        use.edge = edge;
        use.curve = BRep_Tool::CurveOnSurface(edge, forward, use.first, use.last);
        if (use.curve.IsNull()) {
          return;
        }
        const bool reversed = edge.Orientation() == TopAbs_REVERSED;
        use.start = use.curve->Value(reversed ? use.last : use.first);
        use.end = use.curve->Value(reversed ? use.first : use.last);
        uses.push_back(use);
        const TopoDS_Vertex from = TopExp::FirstVertex(edge, true);
        for (std::size_t i = begin; i < begin + count; ++i) {
          if (TopExp::LastVertex(uses[i].edge, true).IsSame(from)) {
            link(i, uses.size() - 1, uses[i].end, uses.back().start);
            break;
          }
        }
      }
    }
  }
  // The uses of each edge; two pieces' uses of one edge are to have one
  // curve (a piece's own seam, the edge twice in it, keeps its two).
  ShapeMap edges;
  std::vector<std::vector<std::size_t>> by_edge;
  for (std::size_t i = 0; i < uses.size(); ++i) {
    const auto k = static_cast<std::size_t>(edges.Add(uses[i].edge));
    if (by_edge.size() < k) {
      by_edge.resize(k);
    }
    by_edge[k - 1].push_back(i);
  }
  for (const std::vector<std::size_t>& on : by_edge) {
    if (on.size() != 2 || uses[on[0]].piece == uses[on[1]].piece) {
      continue;
    }
    const Use& a = uses[on[0]];
    const Use& b = uses[on[1]];
    const double middle = 0.5 * (a.first + a.last);
    link(on[0], on[1], a.curve->Value(middle), b.curve->Value(middle));
  }
  // The uses that go on from one another as they are, in runs; each run
  // moved as one, the largest not at all, the others by the links from it.
  std::vector<std::size_t> parent(uses.size());
  for (std::size_t i = 0; i < parent.size(); ++i) {
    parent[i] = i;
  }
  const auto root = [&parent](std::size_t i) {
    while (parent[i] != i) {
      parent[i] = parent[parent[i]];
      i = parent[i];
    }
    return i;
  };
  for (const Link& l : links) {
    if (l.ku == 0 && l.kv == 0) {
      parent[root(l.a)] = root(l.b);
    }
  }
  std::vector<std::size_t> size(uses.size(), 0);
  for (std::size_t i = 0; i < uses.size(); ++i) {
    ++size[root(i)];
  }
  std::vector<std::size_t> runs;
  for (std::size_t i = 0; i < uses.size(); ++i) {
    if (root(i) == i) {
      runs.push_back(i);
    }
  }
  std::stable_sort(runs.begin(), runs.end(), [&size](std::size_t a, std::size_t b) { return size[a] > size[b]; });
  std::vector<std::optional<std::pair<int, int>>> shift(uses.size());
  // A piece with a seam of its own (an edge closed on it: closed round its
  // surface) keeps all its curves where they are, and the others are moved
  // to meet it: its wire runs from one curve of the seam round to the other,
  // which the explorer's order does not follow through the seam's one
  // vertex, and a seam's two curves moved apart would no longer be a turn
  // apart (a rim continued by a cut's wall, both closed round, then stayed
  // in two faces and the body broke). (The seam: an edge the piece itself
  // takes twice. An edge with two curves on the surface is also one
  // between two pieces whose curves for it lie a period apart, which is
  // what is to be aligned.)
  std::vector<char> seamed(now.size(), 0);
  for (const std::vector<std::size_t>& on : by_edge) {
    for (std::size_t a = 0; a < on.size(); ++a) {
      for (std::size_t b = a + 1; b < on.size(); ++b) {
        if (uses[on[a]].piece == uses[on[b]].piece) {
          seamed[uses[on[a]].piece] = 1;
        }
      }
    }
  }
  // (The runs not placed yet, moved by the links from those placed.)
  const auto grow = [&]() {
    for (bool grew = true; grew;) {
      grew = false;
      for (const Link& l : links) {
        const std::size_t ra = root(l.a);
        const std::size_t rb = root(l.b);
        if (ra == rb) {
          continue;
        }
        if (shift[ra] && !shift[rb]) {
          shift[rb] = std::make_pair(shift[ra]->first + l.ku, shift[ra]->second + l.kv);
          grew = true;
        } else if (shift[rb] && !shift[ra]) {
          shift[ra] = std::make_pair(shift[rb]->first - l.ku, shift[rb]->second - l.kv);
          grew = true;
        }
      }
    }
  };
  for (std::size_t i = 0; i < uses.size(); ++i) {
    if (seamed[uses[i].piece] != 0) {
      shift[root(i)] = std::make_pair(0, 0);
    }
  }
  grow();
  for (const std::size_t start : runs) {
    if (shift[start]) {
      continue;
    }
    shift[start] = std::make_pair(0, 0);
    grow();
  }
  const auto moved_by = [&](std::size_t i) { return *shift[root(i)]; };
  bool any = false;
  for (std::size_t i = 0; i < uses.size() && !any; ++i) {
    any = moved_by(i) != std::make_pair(0, 0);
  }
  if (!any) {
    return;
  }
  // (Not where a face of that surface outside the group shares a moved
  // edge's curve.)
  std::vector<char> in_group(static_cast<std::size_t>(body.face_count()), 0);
  for (const int f : group.faces) {
    in_group[static_cast<std::size_t>(f)] = 1;
  }
  AncestorMap edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  for (int k = 1; k <= edges.Extent(); ++k) {
    const std::vector<std::size_t>& on = by_edge[static_cast<std::size_t>(k - 1)];
    const bool moves =
        std::any_of(on.begin(), on.end(), [&](std::size_t i) { return moved_by(i) != std::make_pair(0, 0); });
    if (!moves || !edge_faces.Contains(edges(k))) {
      continue;
    }
    for (const TopoDS_Shape& face : edge_faces.FindFromKey(edges(k))) {
      const int f = body.face_index(face);
      if (f < 0 || in_group[static_cast<std::size_t>(f)] != 0) {
        continue;
      }
      TopLoc_Location l;
      if (BRep_Tool::Surface(TopoDS::Face(face), l) == surface && l.IsEqual(location)) {
        return;
      }
    }
  }
  BRep_Builder builder;
  int moved = 0;
  for (int k = 1; k <= edges.Extent(); ++k) {
    const std::vector<std::size_t>& on = by_edge[static_cast<std::size_t>(k - 1)];
    const bool moves =
        std::any_of(on.begin(), on.end(), [&](std::size_t i) { return moved_by(i) != std::make_pair(0, 0); });
    if (!moves) {
      continue;
    }
    const TopoDS_Edge edge = TopoDS::Edge(edges(k).Oriented(TopAbs_FORWARD));
    const double tolerance = BRep_Tool::Tolerance(edge);
    occ::handle<Geom2d_Curve> ahead;  // (for the edge taken forward)
    occ::handle<Geom2d_Curve> behind; // (for it taken reversed)
    double first = 0.0;
    double last = 0.0;
    for (const std::size_t i : on) {
      const auto [ku, kv] = moved_by(i);
      const occ::handle<Geom2d_Curve> copy = occ::down_cast<Geom2d_Curve>(uses[i].curve->Copy());
      copy->Translate(gp_Vec2d(ku * pu, kv * pv));
      (uses[i].edge.Orientation() == TopAbs_REVERSED ? behind : ahead) = copy;
      first = uses[i].first;
      last = uses[i].last;
    }
    // (On a face of that surface outside the group the other way round:
    // its curve kept.)
    if (BRep_Tool::IsClosed(edge, surface, location)) {
      double f = 0.0;
      double l = 0.0;
      if (ahead.IsNull()) {
        ahead = BRep_Tool::CurveOnSurface(edge, surface, location, f, l);
      }
      if (behind.IsNull()) {
        behind = BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Reversed()), surface, location, f, l);
      }
    }
    if (ahead.IsNull()) {
      ahead = behind;
    }
    if (behind.IsNull()) {
      behind = ahead;
    }
    const double middle = 0.5 * (first + last);
    if (ahead->Value(middle).Distance(behind->Value(middle)) < 1.0e-9) {
      builder.UpdateEdge(edge, ahead, surface, location, tolerance);
    } else {
      builder.UpdateEdge(edge, ahead, behind, surface, location, tolerance);
    }
    builder.Range(edge, surface, location, first, last);
    ++moved;
    if (import_trace_on()) {
      std::string detail;
      for (const std::size_t i : on) {
        const auto [ku, kv] = moved_by(i);
        char text[96];
        std::snprintf(text, sizeof(text), " piece %d %s by (%d, %d) periods%s", static_cast<int>(uses[i].piece),
                      uses[i].edge.Orientation() == TopAbs_REVERSED ? "reversed" : "forward", ku, kv,
                      BRep_Tool::IsClosed(uses[i].edge, now[uses[i].piece]) ? ", closed on it" : "");
        detail += text;
      }
      std::fprintf(stderr, "geometry:   an edge's curves moved (%d uses, %d links in all):%s\n",
                   static_cast<int>(on.size()), static_cast<int>(links.size()), detail.c_str());
    }
  }
  if (import_trace_on()) {
    std::string names;
    for (const int f : group.faces) {
      names += (names.empty() ? "" : " | ") + first_name(body, f);
    }
    std::fprintf(stderr, "geometry: the curves of %d edges of pieces on one %s moved by whole periods: %s\n", moved,
                 kind_name(adaptor.GetType()), names.c_str());
  }
}

// Whether `edge` of `face` (forward) is an edge that goes nowhere: flagged
// degenerated, its two ends one vertex, and its curve on the face's surface
// within that vertex's tolerance of its start all along (a pole's
// degenerated edge runs along the pole in the parameters, and is none).
// A rounding can leave such an edge of about 1e-13 mm at a corner of its
// face, where its edge along a side meets the edge across it (mitcad#4850).
bool goes_nowhere(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  if (!BRep_Tool::Degenerated(edge)) {
    return false;
  }
  TopoDS_Vertex first, last;
  TopExp::Vertices(edge, first, last);
  if (first.IsNull() || !first.IsSame(last)) {
    return false;
  }
  double f = 0.0, l = 0.0;
  const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, f, l);
  if (curve.IsNull()) {
    return false;
  }
  const BRepAdaptor_Surface surface(face, false);
  const double tolerance = BRep_Tool::Tolerance(first);
  const double du = surface.UResolution(tolerance);
  const double dv = surface.VResolution(tolerance);
  const gp_Pnt2d start = curve->Value(f);
  for (int i = 1; i <= 4; ++i) {
    const gp_Pnt2d p = curve->Value(f + i * (l - f) / 4.0);
    if (std::abs(p.X() - start.X()) > du || std::abs(p.Y() - start.Y()) > dv) {
      return false;
    }
  }
  return true;
}

// The piece with its edges that go nowhere (goes_nowhere) left out of its
// wires: the same face on the same surface, its wires going from the edge
// before such an edge straight on to the edge after it through their common
// vertex. Null where it has none. OCCT's merge (ShapeUpgrade_UnifySameDomain)
// takes a tenth of the shortest edge's length in the parameters as its
// tolerance where one edge of the wire it builds goes on to the next, and
// with such an edge that is its least, 1e-7: there it did not go on from
// one quarter cylinder of a full round to the other where their curves end
// 6e-7 apart at the middle line's end (each within its vertex's
// tolerance), took the middle line for a seam and built a face of one
// quarter and that line a period from the rest of its wire. Where it went
// on, it left the edge as a wire of its own (two wires both outer), and its
// relocation of the pieces' curves for faces that do not wind round the
// surface (port patch 0680) gives up on a degenerated edge (mitcad#4850).
TopoDS_Face without_edges_going_nowhere(const TopoDS_Face& piece, int& left_out) {
  const TopoDS_Face forward = TopoDS::Face(piece.Oriented(TopAbs_FORWARD));
  ShapeMap nowhere;
  for (TopExp_Explorer x(forward, TopAbs_EDGE); x.More(); x.Next()) {
    if (goes_nowhere(TopoDS::Edge(x.Current()), forward)) {
      nowhere.Add(x.Current());
    }
  }
  if (nowhere.IsEmpty()) {
    return TopoDS_Face();
  }
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(forward, location);
  BRep_Builder builder;
  TopoDS_Face face;
  builder.MakeFace(face, surface, location, BRep_Tool::Tolerance(forward));
  for (TopoDS_Iterator w(forward); w.More(); w.Next()) {
    const TopoDS_Shape& old = w.Value();
    if (old.ShapeType() != TopAbs_WIRE) {
      builder.Add(face, old);
      continue;
    }
    // (The wire's edges as it holds them, its own orientation and place
    // given to the new wire.)
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    int edges = 0;
    for (TopoDS_Iterator e(old, false, false); e.More(); e.Next()) {
      if (nowhere.Contains(e.Value().Moved(old.Location()))) {
        ++left_out;
        continue;
      }
      builder.Add(wire, e.Value());
      ++edges;
    }
    if (edges == 0) {
      continue;
    }
    wire.Closed(old.Closed());
    wire.Orientation(old.Orientation());
    wire.Location(old.Location());
    builder.Add(face, wire);
  }
  face.Orientation(piece.Orientation());
  return face;
}

TopoDS_Shape on_reference_surfaces(const Shape& body, const std::vector<SurfaceGroup>& groups,
                                   const std::vector<std::size_t>& chosen,
                                   const occ::handle<BRepTools_ReShape>& reshape) {
  std::vector<std::pair<std::size_t, std::string>> traced;
  for (const std::size_t g : chosen) {
    const SurfaceGroup& group = groups[g];
    TopoDS_Face reference = body.face(group.faces.front());
    const GeomAbs_SurfaceType type = BRepAdaptor_Surface(reference, false).GetType();
    if (type == GeomAbs_Plane) {
      continue;
    }
    // Pieces of a surface of revolution: on the first piece's surface with
    // its whole meridian (one_revolution_surface), as the meridian of the
    // first piece's own surface may end where the others go on (mitcad#4831).
    if (type == GeomAbs_SurfaceOfRevolution) {
      const TopoDS_Face widened = on_whole_revolution(reference);
      if (widened.IsNull()) {
        continue;
      }
      if (!widened.IsSame(reference)) {
        reshape->Replace(reference, widened);
        reference = widened;
      }
    }
    // An extruded spline's pieces: all on their joined curve's extrusion
    // (on_joined_extrusion; the first piece's surface covers its own part
    // of the curve only).
    if (spline_extrusion(reference)) {
      std::vector<TopoDS_Face> pieces;
      for (const int f : group.faces) {
        pieces.push_back(body.face(f));
      }
      const std::vector<TopoDS_Face> moved = on_joined_extrusion(pieces);
      for (std::size_t i = 0; i < moved.size(); ++i) {
        reshape->Replace(pieces[i], moved[i]);
      }
      continue;
    }
    // A face's pieces on B-spline surfaces of their own: all on their
    // surfaces joined (on_joined_spline_surface, mitcad#4936).
    if (type == GeomAbs_BSplineSurface) {
      std::vector<TopoDS_Face> pieces;
      for (const int f : group.faces) {
        pieces.push_back(body.face(f));
      }
      std::string why;
      const std::vector<TopoDS_Face> moved = on_joined_spline_surface(pieces, why);
      if (moved.empty() && import_trace_on()) {
        std::string names;
        for (const int f : group.faces) {
          names += (names.empty() ? "" : " | ") + first_name(body, f);
        }
        std::fprintf(stderr, "geometry: the pieces of one face on B-spline surfaces of their own not joined (%s): %s\n",
                     why.c_str(), names.c_str());
      }
      for (std::size_t i = 0; i < moved.size(); ++i) {
        reshape->Replace(pieces[i], moved[i]);
      }
      continue;
    }
    TopLoc_Location lr;
    const occ::handle<Geom_Surface> sr = BRep_Tool::Surface(reference, lr);
    std::vector<int> placed{group.faces.front()};
    std::vector<int> left(group.faces.begin() + 1, group.faces.end());
    // Next to a placed piece across an edge between them.
    const auto touches = [&](int f) {
      for (const int e : group.inside) {
        const TopoDS_Shape& edge = body.edge(e);
        const auto has = [&](int face) {
          for (TopExp_Explorer x(body.face(face), TopAbs_EDGE); x.More(); x.Next()) {
            if (x.Current().IsSame(edge)) {
              return true;
            }
          }
          return false;
        };
        if (has(f) && std::any_of(placed.begin(), placed.end(), has)) {
          return true;
        }
      }
      return false;
    };
    bool progress = true;
    while (!left.empty() && progress) {
      progress = false;
      for (auto it = left.begin(); it != left.end(); ++it) {
        if (!touches(*it)) {
          continue;
        }
        const TopoDS_Face& piece = body.face(*it);
        TopLoc_Location lp;
        if (BRep_Tool::Surface(piece, lp) != sr || !lp.IsEqual(lr)) {
          const TopoDS_Face moved = on_reference_surface(piece, reference);
          if (!moved.IsNull()) {
            reshape->Replace(piece, moved);
          }
        }
        placed.push_back(*it);
        left.erase(it);
        progress = true;
        break;
      }
    }
    // (Under the import's trace, mitcad#4850: the pieces' spans before they
    // are moved into one span of u; after, below.)
    if (import_trace_on() && BRepAdaptor_Surface(reference, false).IsUPeriodic()) {
      traced.emplace_back(g, placed_spans(body, group, reshape));
    }
    across_the_seam(body, group, reshape);
    periods_aligned(body, group, reshape);
  }
  // Every piece of the groups without its edges that go nowhere
  // (without_edges_going_nowhere, mitcad#4850).
  for (const std::size_t g : chosen) {
    int left_out = 0;
    for (const int f : groups[g].faces) {
      const TopoDS_Shape value = reshape->Value(body.face(f));
      const TopoDS_Face now = TopoDS::Face(value.IsNull() ? body.face(f) : value);
      const TopoDS_Face clean = without_edges_going_nowhere(now, left_out);
      if (!clean.IsNull()) {
        reshape->Replace(body.face(f), clean);
      }
    }
    if (left_out > 0 && import_trace_on()) {
      std::fprintf(stderr, "geometry: edges that go nowhere left out of a group's pieces before the merge: %d\n",
                   left_out);
    }
  }
  // (The traced groups' pieces as they go into the merge, every move of
  // their curves done.)
  for (const auto& [g, before] : traced) {
    std::fprintf(stderr, "geometry: a group's pieces placed:%s\ngeometry: and as they go into the merge:%s\n",
                 before.c_str(), placed_spans(body, groups[g], reshape).c_str());
  }
  return reshape->Apply(body.occt());
}

// The body with the groups `chosen` joined, on a copy of it: null where
// the merge joined none of them or the faces it changed are not valid
// (`invalid` then set) or a group joined into a face winding round its
// axis (winds_round: `winding` gets those, to be joined again without
// them); `unjoined` gets the chosen groups the merge left in pieces. With
// `divide_closed` the faces closed round their surface (their seam) are cut
// in two first (ShapeUpgrade_ShapeDivideClosed), each piece then open:
// OCCT's merge leaves a closed face apart from an open piece of its surface
// that meets it where the closed face's seam runs on along the piece's edge
// (a pin's ring whose seam goes on along the edge of the strip of its
// cylinder below it, mitcad#1336), but joins the open pieces into one face
// closed round it.
// Whether a face name is a modelled thread's own (`F3:thread(…)`,
// `F3:low_thread(…)`, `F3:high_thread(…)`, numbered or not).
bool thread_piece_name(const std::string& name) {
  const std::size_t colon = name.find(':');
  const std::size_t open = name.find('(');
  if (colon == std::string::npos || open == std::string::npos || open < colon) {
    return false;
  }
  const std::string role = name.substr(colon + 1, open - colon - 1);
  return role == "thread" || role == "low_thread" || role == "high_thread";
}

// For the import's trace (mitcad#4850): a face's wires, edge by edge in the
// order the face takes them: the curve's start and end on the face's
// surface and in space the way the wire runs, whether the edge runs twice
// in the face (a seam) or is degenerated, and its tolerance. As text, lines
// ending in a line break, to print now or later: the merge writes the
// curves of the edges it keeps in place (mitcad#4925), so a piece's edges
// read after it show the joined face's curves, not those the piece had.
std::string face_edges_text(const char* what, const TopoDS_Face& face) {
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(forward, location);
  std::string text;
  char line[400];
  std::snprintf(line, sizeof line, "geometry: wires of %s (%s, surface %p):\n", what,
                face.Orientation() == TopAbs_REVERSED ? "reversed" : "forward",
                static_cast<const void*>(surface.get()));
  text += line;
  int w = 0;
  for (TopoDS_Iterator wi(forward); wi.More(); wi.Next()) {
    if (wi.Value().ShapeType() != TopAbs_WIRE) {
      continue;
    }
    ++w;
    for (TopExp_Explorer x(wi.Value(), TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
      double f = 0.0, l = 0.0;
      const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, forward, f, l);
      const bool reversed = edge.Orientation() == TopAbs_REVERSED;
      gp_Pnt2d a, b;
      if (!curve.IsNull()) {
        a = curve->Value(reversed ? l : f);
        b = curve->Value(reversed ? f : l);
      }
      const gp_Pnt p = BRep_Tool::Pnt(TopExp::FirstVertex(edge, true));
      const gp_Pnt q = BRep_Tool::Pnt(TopExp::LastVertex(edge, true));
      std::snprintf(line, sizeof line,
                    "geometry: wire %d edge %p%s%s%s: uv (%.17g, %.9g) to (%.17g, %.9g), (%.6g, %.6g, %.6g) to "
                    "(%.6g, %.6g, %.6g), tolerance %.3g\n",
                    w, static_cast<const void*>(edge.TShape().get()), reversed ? " reversed" : "",
                    BRep_Tool::IsClosed(edge, forward) ? " seam" : "", BRep_Tool::Degenerated(edge) ? " degenerated" : "",
                    a.X(), a.Y(), b.X(), b.Y(), p.X(), p.Y(), p.Z(), q.X(), q.Y(), q.Z(), BRep_Tool::Tolerance(edge));
      text += line;
    }
  }
  return text;
}

// A joined plane that holds both a modelled thread's piece and a face of
// the body keeps the body face's names only (mitcad#3554). Where a thread's
// face lies inside its crest, the thread fills the band between them, and
// the band's flat end lies on the body's end face; a join after it (a
// rounding's) makes them one face, which is the body's face as before. With
// the thread's names too, its edges were named after them (the names sort,
// and a thread's feature number can sort before the body's: `F11:…` before
// `F2:…`), so that a vise's chamfer and rounding found no edge of the base's
// end face once a larger clearance widened the hole past the thread's
// minor diameter. Other faces keep their names.
void body_face_over_thread_end(const TopoDS_Face& face, NameList& names) {
  if (std::none_of(names.begin(), names.end(), thread_piece_name) ||
      std::all_of(names.begin(), names.end(), thread_piece_name) ||
      BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
    return;
  }
  names.erase(std::remove_if(names.begin(), names.end(), thread_piece_name), names.end());
}

// (mitcad#5044) The merge's result with each face's wire of one edge of no
// length whose ends are one vertex put into another wire of the face that
// passes through that vertex (`history` gets the faces changed). The merge
// builds a joined face's wires from its pieces' edges by their vertices,
// and such an edge (a rounding's quarter cylinder ending on an edge of
// 1e-13 mm at a corner) closes a wire of its own there: the joined face was
// not valid, its wires nested wrongly, where each piece had the edge in its
// wire. Faces without such a wire stay as they are.
TopoDS_Shape with_loose_loops_in_wires(const TopoDS_Shape& shape, const occ::handle<BRepTools_History>& history) {
  const occ::handle<BRepTools_ReShape> fix = new BRepTools_ReShape();
  BRep_Builder builder;
  bool any = false;
  ShapeMap seen;
  for (TopExp_Explorer x(shape, TopAbs_FACE); x.More(); x.Next()) {
    const TopoDS_Face& face = TopoDS::Face(x.Current());
    const int known = seen.Extent();
    if (seen.Add(face) <= known) {
      continue;
    }
    std::vector<TopoDS_Shape> wires;
    for (TopoDS_Iterator w(face); w.More(); w.Next()) {
      wires.push_back(w.Value());
    }
    if (wires.size() < 2) {
      continue;
    }
    std::vector<TopoDS_Shape> loose(wires.size());
    for (std::size_t i = 0; i < wires.size(); ++i) {
      int count = 0;
      TopoDS_Shape only;
      for (TopoDS_Iterator e(wires[i]); e.More(); e.Next()) {
        ++count;
        only = e.Value();
      }
      if (count != 1 || only.ShapeType() != TopAbs_EDGE) {
        continue;
      }
      const TopoDS_Edge& edge = TopoDS::Edge(only);
      if (BRep_Tool::Degenerated(edge) || !TopExp::FirstVertex(edge).IsSame(TopExp::LastVertex(edge))) {
        continue;
      }
      const double length = GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edge));
      if (length < 2.0 * std::max(BRep_Tool::Tolerance(edge), Precision::Confusion())) {
        loose[i] = only;
      }
    }
    // Each such edge into the first other wire through its vertex.
    std::vector<std::vector<TopoDS_Shape>> added(wires.size());
    std::vector<char> taken(wires.size(), 0);
    for (std::size_t i = 0; i < wires.size(); ++i) {
      if (loose[i].IsNull()) {
        continue;
      }
      const TopoDS_Vertex vertex = TopExp::FirstVertex(TopoDS::Edge(loose[i]));
      for (std::size_t j = 0; j < wires.size(); ++j) {
        if (!loose[j].IsNull()) {
          continue;
        }
        ShapeMap vertices;
        TopExp::MapShapes(wires[j], TopAbs_VERTEX, vertices);
        if (vertices.Contains(vertex)) {
          added[j].push_back(loose[i]);
          taken[i] = 1;
          break;
        }
      }
    }
    if (std::none_of(taken.begin(), taken.end(), [](char t) { return t != 0; })) {
      continue;
    }
    TopoDS_Face changed = TopoDS::Face(face.EmptyCopied());
    for (std::size_t j = 0; j < wires.size(); ++j) {
      if (taken[j] != 0) {
        continue;
      }
      if (added[j].empty()) {
        builder.Add(changed, wires[j]);
        continue;
      }
      TopoDS_Wire wire;
      builder.MakeWire(wire);
      for (TopoDS_Iterator e(wires[j]); e.More(); e.Next()) {
        builder.Add(wire, e.Value());
      }
      for (const TopoDS_Shape& edge : added[j]) {
        builder.Add(wire, edge);
      }
      wire.Closed(wires[j].Closed());
      builder.Add(changed, wire);
    }
    fix->Replace(face, changed);
    any = true;
    if (import_trace_on()) {
      std::fprintf(stderr, "geometry: a joined face's wire of one edge of no length put into its other wire\n");
    }
  }
  if (!any) {
    return shape;
  }
  const TopoDS_Shape fixed = fix->Apply(shape);
  history->Merge(fix->History());
  return fixed;
}

// (mitcad#5615, mitcad#5727) Whether the faces all lie on planes and each
// face, over its bounds, within twice kOneSurface of the first face's plane
// (plane_deviation_over_face; two pieces each within kOneSurface of the
// plane they go on): pieces on one plane, at most a hair off it where they
// are, whatever the angle between their planes. `widest` gets the widest
// angle (rad) between the first face's plane and another's (either way
// along their normals).
bool on_one_plane(const Shape& body, const std::vector<int>& faces, double& widest) {
  widest = 0.0;
  std::optional<gp_Pln> first;
  for (const int f : faces) {
    const BRepAdaptor_Surface surface(body.face(f), false);
    if (surface.GetType() != GeomAbs_Plane) {
      return false;
    }
    const gp_Pln plane = surface.Plane();
    if (!first) {
      first = plane;
      continue;
    }
    if (!(plane_deviation_over_face(body.face(f), surface, *first) <= 2.0 * kOneSurface)) {
      return false;
    }
    const double turn = first->Axis().Direction().Angle(plane.Axis().Direction());
    widest = std::max(widest, std::min(turn, kHalfTurn - turn));
  }
  return first.has_value();
}

// (mitcad#5615) The edges of the joined faces `faces` (those not in `kept`)
// whose curves lie off their face's surface by more than their tolerance
// but within the pieces' own distance on one surface (twice kOneSurface:
// two pieces each within it of the surface they go on) given that distance
// as their tolerance, their vertices at least as much. The merge takes
// planes within kOneSurface for one and writes the curves of their edges on
// the joined plane, but leaves the edges' tolerances as they were: the walls
// of two lines of a sketch 0.78e-6 mm apart, joined as the file stores them,
// were refused as not valid (their edges' curves off the surface), and the
// extrusion kept the wall in two faces. Edges further off stay as they are
// (the join then is refused as before). The faces are the join's own copy's.
void edges_on_joined_surfaces(const ShapeMap& faces, const ShapeMap& kept) {
  const double limit = 2.0 * kOneSurface;
  ShapeAnalysis_Edge analysis;
  BRep_Builder builder;
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Face& face = TopoDS::Face(faces(i));
    if (kept.Contains(face)) {
      continue;
    }
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      // (The deviation compared here, not the call's answer: the call
      // answers true where it found a problem, the deviation over the
      // edge's tolerance or the edge not same-parameter, against what its
      // declaration says; read as "fine", it left exactly the edges off
      // the joined plane as they were.)
      double deviation = 0.0;
      analysis.CheckSameParameter(edge, face, deviation);
      if (!(deviation > BRep_Tool::Tolerance(edge)) || !(deviation <= limit)) {
        continue;
      }
      builder.UpdateEdge(edge, deviation);
      for (TopoDS_Iterator v(edge); v.More(); v.Next()) {
        const TopoDS_Vertex& vertex = TopoDS::Vertex(v.Value());
        if (BRep_Tool::Tolerance(vertex) < deviation) {
          builder.UpdateVertex(vertex, deviation);
        }
      }
    }
  }
}

// (mitcad#5884) `result`, the merge of the `chosen` groups of `body`, with
// the edges along each joined B-spline face's boundary joined into one edge
// (join_edges) through the vertices where an edge between the face's pieces
// ended. The merge (ShapeUpgrade_UnifySameDomain) joins a joined face's
// boundary edges only where they are lines or circles of one curve; along a
// rounding's pieces joined on one surface (on_joined_spline_surface) it
// left each such vertex with two edges between the same two faces, the
// pieces' own B-spline boundaries meeting tangentially. A rounding's
// corner beside such a vertex walks from face to face round its vertex
// along their edges, and with the same two faces on both sides of the
// vertex found no face to go on to: the geometry kernel could not end a
// rounding of the valley between two tubes at the plate where the tubes'
// foot roundings meet (0.14 mm from such a vertex), "two faces met round
// the vertex share no edge". With the pieces left apart (their joint edge
// there, a third edge at the vertex) it could; the file's own body has
// the foot roundings' edges with the plate whole. Joined
// within kOneSurfaceAngle at the vertex, rational curves too (a rounding's
// boundaries are), with the continuity the pieces had (the rounding's G1
// with the plate). `history` gets the joining's history.
TopoDS_Shape with_whole_edges_at_joint_ends(const Shape& body, const std::vector<SurfaceGroup>& groups,
                                            const std::vector<std::size_t>& chosen, const TopoDS_Shape& result,
                                            const occ::handle<BRepTools_History>& history) {
  ShapeMap joint_ends;
  ShapeMap joined_faces;
  for (const std::size_t g : chosen) {
    const SurfaceGroup& group = groups[g];
    if (group.faces.empty() || group.inside.empty() ||
        BRepAdaptor_Surface(body.face(group.faces.front()), false).GetType() != GeomAbs_BSplineSurface) {
      continue;
    }
    for (const int e : group.inside) {
      for (TopoDS_Iterator v(body.edge(e)); v.More(); v.Next()) {
        joint_ends.Add(v.Value());
        for (const TopoDS_Shape& image : history->Modified(v.Value())) {
          joint_ends.Add(image);
        }
      }
    }
    for (const int f : group.faces) {
      const TopoDS_Shape& piece = body.face(f);
      if (history->IsRemoved(piece)) {
        continue;
      }
      const NCollection_List<TopoDS_Shape>& modified = history->Modified(piece);
      if (modified.IsEmpty()) {
        joined_faces.Add(piece);
      }
      for (const TopoDS_Shape& image : modified) {
        joined_faces.Add(image);
      }
    }
  }
  if (joint_ends.IsEmpty() || joined_faces.IsEmpty()) {
    return result;
  }
  const occ::handle<BRepTools_ReShape> reshape = new BRepTools_ReShape();
  EdgeJoinRules rules;
  rules.only_at = &joint_ends;
  rules.angle = kOneSurfaceAngle;
  rules.rational_too = true;
  rules.keep_continuity = true;
  EdgeJoinCounts counts;
  const TopoDS_Shape joined = join_edges(result, joined_faces, reshape, &counts, rules);
  if (import_trace_on() && counts.runs > 0) {
    std::fprintf(stderr,
                 "geometry: a joined B-spline face's edges at the ends of its pieces' joints: %d runs, %d joined of "
                 "%d edges, kept %d past their tolerance, %d on a seam or without curves\n",
                 counts.runs, counts.joined, counts.edges_joined, counts.kept_tolerance, counts.kept_seam);
  }
  if (counts.joined == 0) {
    return result;
  }
  history->Merge(reshape->History());
  return joined;
}

ShapePtr joined_groups(const Shape& body, const std::vector<SurfaceGroup>& groups,
                       const std::vector<std::size_t>& chosen, std::vector<std::size_t>& unjoined,
                       std::vector<std::size_t>& winding, bool& invalid, bool divide_closed = false) {
  winding.clear();
  unjoined.clear();
  invalid = false;
  const ShapePtr own = working_copy(body);
  own_pcurves(own->occt());
  // (mitcad#4925) The copy's faces with their edges' curves on them before
  // the merge, which writes such curves in place also on faces it leaves
  // as they were (FaceCurves).
  const FaceCurves curves_before(own->occt());
  // Only the edges between the faces of a group can go, and only the edges
  // along those faces' boundaries join.
  std::vector<char> free_edge(static_cast<std::size_t>(own->edge_count()), 0);
  ShapeMap free_vertices;
  for (const std::size_t g : chosen) {
    for (const int e : groups[g].inside) {
      free_edge[static_cast<std::size_t>(e)] = 1;
    }
    for (const int f : groups[g].faces) {
      TopExp::MapShapes(own->face(f), TopAbs_VERTEX, free_vertices);
      // (A piece's seam too: the merge keeps the edges it is to keep
      // inside the faces it joins, which a seam is.)
      for (TopExp_Explorer x(own->face(f), TopAbs_EDGE); x.More(); x.Next()) {
        if (BRep_Tool::IsClosed(TopoDS::Edge(x.Current()), own->face(f))) {
          free_edge[static_cast<std::size_t>(own->edge_index(x.Current()))] = 1;
        }
      }
    }
  }
  if (divide_closed) {
    // (Every closed face's seam, as the cuts below make two pieces of
    // every closed face, which the merge joins again across their cut and
    // their seam into one face closed round its surface.)
    for (int f = 0; f < own->face_count(); ++f) {
      for (TopExp_Explorer x(own->face(f), TopAbs_EDGE); x.More(); x.Next()) {
        if (BRep_Tool::IsClosed(TopoDS::Edge(x.Current()), own->face(f))) {
          free_edge[static_cast<std::size_t>(own->edge_index(x.Current()))] = 1;
        }
      }
    }
  }
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> keep;
  for (int e = 0; e < own->edge_count(); ++e) {
    if (free_edge[static_cast<std::size_t>(e)] == 0) {
      keep.Add(own->edge(e));
    }
  }
  for (int v = 0; v < own->vertex_count(); ++v) {
    if (!free_vertices.Contains(own->vertex(v))) {
      keep.Add(own->vertex(v));
    }
  }
  const occ::handle<BRepTools_ReShape> reshape = new BRepTools_ReShape();
  TopoDS_Shape input = on_reference_surfaces(*own, groups, chosen, reshape);
  occ::handle<BRepTools_History> divided;
  if (divide_closed) {
    ShapeUpgrade_ShapeDivideClosed divide(input);
    divide.SetNbSplitPoints(1);
    divide.Perform();
    if (!divide.Status(ShapeExtend_DONE) || divide.Result().IsNull()) {
      unjoined = chosen;
      return nullptr;
    }
    input = divide.Result();
    divided = divide.GetContext()->History();
    // (The kept edges the cuts split: their pieces kept.)
    NCollection_List<TopoDS_Shape> pieces;
    for (NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>::Iterator k(keep); k.More(); k.Next()) {
      for (const TopoDS_Shape& piece : divided->Modified(k.Key())) {
        pieces.Append(piece);
      }
    }
    for (const TopoDS_Shape& piece : pieces) {
      keep.Add(piece);
    }
  }
  // (Under the import's trace, mitcad#4850: each piece's wires as it goes
  // into the merge, with its box, for a refused join's trace below; read
  // after the merge, the edges it keeps show the curves it wrote.)
  std::vector<std::pair<Bnd_Box, std::string>> entering;
  if (import_trace_on()) {
    for (const std::size_t g : chosen) {
      for (const int f : groups[g].faces) {
        const TopoDS_Shape value = reshape->Value(own->face(f));
        const TopoDS_Face piece = TopoDS::Face(value.IsNull() ? own->face(f) : value);
        Bnd_Box at;
        BRepBndLib::Add(piece, at);
        entering.emplace_back(at, face_edges_text("a piece of it as it went into the merge", piece));
      }
    }
  }
  // (mitcad#5727) The merge's angle wide enough for the groups whose faces
  // lie on one plane over their bounds (on_one_plane) with planes more than
  // kOneSurfaceAngle apart, which it otherwise leaves apart. It removes only
  // the edges inside the groups, so no other faces join by it.
  double angle = kOneSurfaceAngle;
  for (const std::size_t g : chosen) {
    double widest = 0.0;
    if (on_one_plane(*own, groups[g].faces, widest) && widest > kOneSurfaceAngle) {
      angle = std::max(angle, widest + kOneSurfaceAngle);
    }
  }
  ShapeUpgrade_UnifySameDomain unify(input, true, true, false);
  unify.KeepShapes(keep);
  unify.SetLinearTolerance(kOneSurface);
  unify.SetAngularTolerance(angle);
  unify.SetSafeInputMode(true);
  unify.AllowInternalEdges(false);
  unify.Build();
  TopoDS_Shape result = unify.Shape();
  if (result.IsNull() || unify.History().IsNull()) {
    invalid = true;
    return nullptr;
  }
  const occ::handle<BRepTools_History> history = reshape->History();
  if (!divided.IsNull()) {
    history->Merge(divided);
  }
  history->Merge(unify.History());
  result = with_loose_loops_in_wires(result, history);
  result = with_whole_edges_at_joint_ends(*own, groups, chosen, result, history);
  ShapeMap result_faces;
  TopExp::MapShapes(result, TopAbs_FACE, result_faces);
  for (const std::size_t g : chosen) {
    ShapeMap images;
    for (const int f : groups[g].faces) {
      const TopoDS_Shape& piece = own->face(f);
      if (history->IsRemoved(piece)) {
        continue;
      }
      const NCollection_List<TopoDS_Shape>& modified = history->Modified(piece);
      if (modified.IsEmpty()) {
        images.Add(piece);
      }
      for (const TopoDS_Shape& image : modified) {
        if (result_faces.Contains(image)) {
          images.Add(image);
        }
      }
    }
    if (images.Extent() != 1) {
      unjoined.push_back(g);
    } else if (winds_round(TopoDS::Face(images(1)))) {
      winding.push_back(g);
    }
  }
  if (!winding.empty() || unjoined.size() == chosen.size()) {
    return nullptr;
  }
  // (The faces the merge left as they were are the body's: valid as it
  // was found. Not those whose edges' curves on them it wrote anew in
  // place, mitcad#4925.)
  ShapeMap kept;
  curves_before.add_kept(kept);
  // (mitcad#5615) The faces joined from groups on one plane (a hair apart):
  // their edges off the joined plane get their distance from it as their
  // tolerance (edges_on_joined_surfaces). Since mitcad#5727 that is every
  // group of faces that lie on one plane over their bounds (on_one_plane),
  // whatever the angle between their planes: the rule that lets two planes
  // into a group (one_plane_over_faces) judges them by that deviation too.
  ShapeMap on_parallel;
  for (const std::size_t g : chosen) {
    double widest = 0.0;
    if (!on_one_plane(*own, groups[g].faces, widest)) {
      continue;
    }
    for (const int f : groups[g].faces) {
      for (const TopoDS_Shape& image : history->Modified(own->face(f))) {
        if (result_faces.Contains(image)) {
          on_parallel.Add(image);
        }
      }
    }
  }
  edges_on_joined_surfaces(on_parallel, kept);
  if (!is_valid_where_changed(result, kept)) {
    // (What the checker found first, and where, under the import's trace,
    // mitcad#4762.)
    if (import_trace_on()) {
      if (const std::optional<CheckFinding> finding = check_finding(result)) {
        Bnd_Box box;
        BRepBndLib::Add(finding->shape, box);
        double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
        if (!box.IsVoid()) {
          box.Get(x0, y0, z0, x1, y1, z1);
        }
        std::fprintf(stderr, "geometry: the same-surface join is not valid:%s %s from (%.6g, %.6g, %.6g) to "
                     "(%.6g, %.6g, %.6g)%s%s\n", finding->text.c_str(), finding->kind, x0, y0, z0, x1, y1, z1,
                     finding->cause_kind[0] != '\0' ? ", cause in its " : "", finding->cause_kind);
        // (The face's wires, and those of the pieces it was joined from as
        // they went into the merge, edge by edge in full precision,
        // mitcad#4850.)
        const TopoDS_Shape face = finding->face();
        if (!face.IsNull() && !box.IsVoid()) {
          std::fputs(face_edges_text("the joined face", TopoDS::Face(face)).c_str(), stderr);
          for (const auto& [at, text] : entering) {
            if (!at.IsOut(box)) {
              std::fputs(text.c_str(), stderr);
            }
          }
        }
        // (mitcad#4936: the pieces of the groups there as the merge got
        // them, their parameters' bounds and edges, and the faces the merge
        // made of them: wires and edges.)
        for (const std::size_t g : chosen) {
          bool near = false;
          for (const int f : groups[g].faces) {
            Bnd_Box piece;
            BRepBndLib::Add(own->face(f), piece);
            near = near || (!box.IsVoid() && !piece.IsOut(box));
          }
          if (!near || groups[g].faces.size() > 6) {
            continue;
          }
          for (const int f : groups[g].faces) {
            const TopoDS_Shape moved = reshape->Value(own->face(f));
            if (moved.IsNull() || moved.ShapeType() != TopAbs_FACE) {
              continue;
            }
            const TopoDS_Face& merged_face = TopoDS::Face(moved);
            double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
            BRepTools::UVBounds(merged_face, u0, u1, v0, v1);
            std::string edges;
            for (TopExp_Explorer x(merged_face, TopAbs_EDGE); x.More(); x.Next()) {
              const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
              double f0 = 0.0, f1 = 0.0;
              const occ::handle<Geom2d_Curve> c = BRep_Tool::CurveOnSurface(edge, merged_face, f0, f1);
              char text[160];
              if (c.IsNull()) {
                std::snprintf(text, sizeof text, " [no curve]");
              } else {
                const gp_Pnt2d a = c->Value(f0);
                const gp_Pnt2d b = c->Value(f1);
                std::snprintf(text, sizeof text, " [%s%s (%.6g, %.6g)-(%.6g, %.6g)%s]",
                              edge.Orientation() == TopAbs_REVERSED ? "r" : "f",
                              BRep_Tool::IsClosed(edge, merged_face) ? " seam" : "", a.X(), a.Y(), b.X(), b.Y(),
                              keep.Contains(edge) ? " kept" : "");
              }
              edges += text;
            }
            std::fprintf(stderr, "geometry:   piece %s on %s, u %.6g..%.6g, v %.6g..%.6g, %s; edges%s\n",
                         first_name(*own, f).c_str(), kind_name(BRepAdaptor_Surface(merged_face, false).GetType()), u0,
                         u1, v0, v1, merged_face.Orientation() == TopAbs_REVERSED ? "reversed" : "forward",
                         edges.c_str());
          }
        }
        for (TopExp_Explorer x(result, TopAbs_FACE); x.More(); x.Next()) {
          Bnd_Box face_box;
          BRepBndLib::Add(x.Current(), face_box);
          if (box.IsVoid() || face_box.IsOut(box) || kept.Contains(x.Current())) {
            continue;
          }
          std::string wires;
          for (TopoDS_Iterator w(x.Current()); w.More(); w.Next()) {
            int edges = 0;
            TopoDS_Edge only;
            for (TopExp_Explorer e(w.Value(), TopAbs_EDGE); e.More(); e.Next()) {
              ++edges;
              only = TopoDS::Edge(e.Current());
            }
            wires += " " + std::to_string(edges);
            // (mitcad#5044: a wire of one edge, its length and whether its
            // ends are one vertex.)
            if (edges == 1 && !BRep_Tool::Degenerated(only)) {
              char text[96];
              std::snprintf(text, sizeof text, " (%.3g mm, %s)", GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(only)),
                            TopExp::FirstVertex(only).IsSame(TopExp::LastVertex(only)) ? "one vertex" : "two vertices");
              wires += text;
            }
          }
          // (mitcad#5098: each edge of the face without its curve on the
          // face's surface (for either way the face takes it), its length
          // and curve kind, and whether a piece of the groups had it as its
          // seam.)
          const TopoDS_Face& joined_face = TopoDS::Face(x.Current());
          for (TopExp_Explorer e(joined_face, TopAbs_EDGE); e.More(); e.Next()) {
            const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
            double f0 = 0.0;
            double f1 = 0.0;
            if (BRep_Tool::Degenerated(edge) || !BRep_Tool::CurveOnSurface(edge, joined_face, f0, f1).IsNull()) {
              continue;
            }
            bool piece_seam = false;
            for (const std::size_t g : chosen) {
              for (const int f : groups[g].faces) {
                const TopoDS_Shape moved = reshape->Value(own->face(f));
                const TopoDS_Shape& piece = moved.IsNull() ? own->face(f) : moved;
                for (TopExp_Explorer y(piece, TopAbs_EDGE); y.More() && !piece_seam; y.Next()) {
                  piece_seam = y.Current().IsSame(edge) && BRep_Tool::IsClosed(edge, TopoDS::Face(piece));
                }
              }
            }
            const BRepAdaptor_Curve curve(edge);
            char text[128];
            std::snprintf(text, sizeof text, " [no curve: %.3g mm, curve kind %d, %s%s]",
                          GCPnts_AbscissaPoint::Length(curve), static_cast<int>(curve.GetType()),
                          edge.Orientation() == TopAbs_REVERSED ? "reversed" : "forward",
                          piece_seam ? ", a piece's seam" : "");
            wires += text;
          }
          std::fprintf(stderr, "geometry:   joined face there: wires of edges%s\n", wires.c_str());
        }
      }
    }
    invalid = true;
    return nullptr;
  }
  FaceNamer namer(result);
  namer.carry(*history, *own);
  namer.edit_names(body_face_over_thread_end);
  namer.set_unified(body.unified());
  const ShapePtr joined = namer.shape();
  joined->copy_notes(body);
  if (body.checked_valid().value_or(false)) {
    joined->set_checked_valid(true);
  }
  return joined;
}

// The first names of a group's faces, for a message.
std::string group_names(const Shape& body, const SurfaceGroup& group) {
  std::string names;
  for (const int f : group.faces) {
    if (!body.face_names(f).empty()) {
      names += (names.empty() ? "" : ", ") + body.face_names(f).front();
    }
  }
  return names;
}

// Whether `edge`, closed on the torus face `forward`, is a seam of it the
// long way round the axis, where the tube closes: one v along the edge, its
// two curves on the face a turn of the tube apart. Every torus face that
// goes all round its tube has one beside the seam round the tube.
bool closes_the_tube(const TopoDS_Edge& edge, const TopoDS_Face& forward) {
  if (BRepAdaptor_Surface(forward, false).GetType() != GeomAbs_Torus) {
    return false;
  }
  double f = 0.0, l = 0.0, other_f = 0.0, other_l = 0.0;
  const occ::handle<Geom2d_Curve> one = BRep_Tool::CurveOnSurface(edge, forward, f, l);
  const occ::handle<Geom2d_Curve> other =
      BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Reversed()), forward, other_f, other_l);
  if (one.IsNull() || other.IsNull()) {
    return false;
  }
  const double v = one->Value(f).Y();
  for (const double t : {0.0, 0.5, 1.0}) {
    const double at = f + t * (l - f);
    if (std::abs(one->Value(at).Y() - v) > 1.0e-9 ||
        std::abs(std::abs(other->Value(at).Y() - v) - kTurn) > 1.0e-9) {
      return false;
    }
  }
  return true;
}

// Whether a torus face closed both ways, round the axis and round its tube
// (closes_the_tube), has a seam elsewhere than where its surface closes (u
// or v a whole number of turns). OCCT's healing gives a torus face it
// finds without an outer boundary (ShapeFix_Face::FixAddNaturalBound) seams
// opposite the face's holes, the one round the tube an approximated curve up
// to 1e-5 mm off the torus. The checker passes the face, but the booleans
// missed sections crossing such a seam at a shallow angle (mitcad#6097;
// OCCT's own fault is port patch 6103's), and the exact seams of the pieces
// are the better ones. Not a band of a torus between two rims (a rounded
// rim's quarter tube): its one seam runs round the tube at one u, which the
// healing (ShapeFix_Face::FixMissingSeam) puts at the rims' vertex nearest
// u = 0 so as to split no edge, seldom at u = 0 itself. Refused for that,
// the band kept the cut its pieces were joined at as a slanted seam, and
// the next cut beside it left the face's outline open (mitcad#5992: the
// second of four roundings beside a ring, each ended on its end planes).
bool seam_off_the_torus_seams(const TopoDS_Face& face) {
  if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Torus) {
    return false;
  }
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  const auto off = [](double parameter) {
    return std::abs(parameter - kTurn * std::round(parameter / kTurn)) > 1.0e-9;
  };
  bool round_the_tube = false;
  bool any_off = false;
  for (TopExp_Explorer x(forward, TopAbs_EDGE); x.More(); x.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
    if (BRep_Tool::Degenerated(edge) || !BRep_Tool::IsClosed(edge, forward)) {
      continue;
    }
    double f = 0.0, l = 0.0;
    const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, forward, f, l);
    if (curve.IsNull()) {
      continue;
    }
    const gp_Pnt2d at = curve->Value(0.5 * (f + l));
    const bool tube = closes_the_tube(edge, forward);
    round_the_tube = round_the_tube || tube;
    any_off = any_off || off(tube ? at.Y() : at.X());
  }
  return round_the_tube && any_off;
}

// Whether a face closed round its surface's axis (a cylinder, cone, sphere
// or torus) has its seam at more than one angle, or holds on both of its
// sides an edge that is no seam line: pieces with their seams at other
// angles joined (OCCT's merge keeps each piece's seam), the rim between the
// seams left between them as an edge. A torus' other seam, where its tube
// closes (closes_the_tube), is none of that: a ring joined with a collar
// was made anew without its seams for it (mitcad#6097).
bool seam_in_pieces(const TopoDS_Face& face) {
  const GeomAbs_SurfaceType type = BRepAdaptor_Surface(face, false).GetType();
  if (type != GeomAbs_Cylinder && type != GeomAbs_Cone && type != GeomAbs_Sphere && type != GeomAbs_Torus) {
    return false;
  }
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  std::optional<double> angle;
  for (TopExp_Explorer x(forward, TopAbs_EDGE); x.More(); x.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
    if (BRep_Tool::Degenerated(edge) || !BRep_Tool::IsClosed(edge, forward) || closes_the_tube(edge, forward)) {
      continue;
    }
    double f = 0.0, l = 0.0;
    const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, forward, f, l);
    if (curve.IsNull()) {
      continue;
    }
    const gp_Pnt2d a = curve->Value(f);
    const gp_Pnt2d b = curve->Value(l);
    const gp_Pnt2d m = curve->Value(0.5 * (f + l));
    // (A seam runs along v at one u.)
    if (std::abs(a.X() - b.X()) > 1.0e-9 || std::abs(a.X() - m.X()) > 1.0e-9) {
      return true;
    }
    const double u = a.X() - kTurn * std::floor(a.X() / kTurn);
    if (angle) {
      const double apart = std::abs(u - *angle);
      if (std::min(apart, kTurn - apart) > 1.0e-9) {
        return true;
      }
    }
    angle = u;
  }
  return false;
}

ShapePtr reshaped(const Shape& body, const Shape& own, const occ::handle<ShapeBuild_ReShape>& context,
                  const std::vector<std::vector<int>>& joined, const FaceCurves& curves_before);

// Gives the edges of `shape` that a healing left with other ranges or
// parameters on their faces than their curves have (their flags say so) the
// curves' own, in place.
void parameters_as_curves(const TopoDS_Shape& shape) {
  BRep_Builder builder;
  for (TopExp_Explorer x(shape, TopAbs_EDGE); x.More(); x.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
    if (!BRep_Tool::Degenerated(edge) && (!BRep_Tool::SameRange(edge) || !BRep_Tool::SameParameter(edge))) {
      BRepLib::SameRange(edge);
      builder.SameParameter(edge, false);
      BRepLib::SameParameter(edge, BRep_Tool::Tolerance(edge));
    }
  }
}

// `body` with each face whose seam is in pieces (seam_in_pieces) made anew
// from its other edges with one seam (OCCT's shape healing, its missing
// seam put in: the edges of the rims it crosses split there, in the
// neighbouring faces too). Faces it cannot make so stay as they are. With
// `unchanged` (join_same_surfaces_near) only the faces not among it;
// `seams`, when given, gets the count of the faces to make anew.
ShapePtr with_single_seams(const ShapePtr& body, const ShapeMap* unchanged = nullptr, int* seams = nullptr) {
  std::vector<int> faces;
  for (int i = 0; i < body->face_count(); ++i) {
    if ((unchanged == nullptr || !unchanged->Contains(body->face(i))) && seam_in_pieces(body->face(i))) {
      faces.push_back(i);
    }
  }
  if (seams != nullptr) {
    *seams = static_cast<int>(faces.size());
  }
  if (faces.empty()) {
    return body;
  }
  const ShapePtr own = working_copy(*body);
  own_pcurves(own->occt());
  // (mitcad#5052) Before the healing below, which writes edges' curves in
  // place, also on the neighbours it leaves as they were (reshaped).
  const FaceCurves curves_before(own->occt());
  const occ::handle<ShapeBuild_ReShape> context = new ShapeBuild_ReShape();
  bool any = false;
  for (const int i : faces) {
    try {
      OCC_CATCH_SIGNALS
      const TopoDS_Face forward = TopoDS::Face(own->face(i).Oriented(TopAbs_FORWARD));
      const occ::handle<NCollection_HSequence<TopoDS_Shape>> edges = new NCollection_HSequence<TopoDS_Shape>();
      for (TopExp_Explorer x(forward, TopAbs_EDGE); x.More(); x.Next()) {
        if (!BRep_Tool::IsClosed(TopoDS::Edge(x.Current()), forward)) {
          edges->Append(x.Current());
        }
      }
      const occ::handle<NCollection_HSequence<TopoDS_Shape>> wires =
          ShapeAnalysis_FreeBounds::ConnectEdgesToWires(edges, Precision::Confusion(), true);
      TopLoc_Location location;
      BRep_Builder builder;
      TopoDS_Face bare;
      builder.MakeFace(bare, BRep_Tool::Surface(forward, location), location, BRep_Tool::Tolerance(forward));
      for (const TopoDS_Shape& wire : *wires) {
        builder.Add(bare, wire);
      }
      ShapeFix_Face fix(bare);
      fix.SetContext(context);
      fix.Perform();
      // (The result as the context holds it, which is what the body gets:
      // fix.Face() is still the face without the outer boundary the healing
      // gave a torus, so its seams were not looked at below, mitcad#6097.)
      const TopoDS_Shape healed = fix.Result();
      if (healed.IsNull() || healed.ShapeType() != TopAbs_FACE) {
        continue;
      }
      const TopoDS_Face fixed = TopoDS::Face(healed);
      // (The rims' edges the healing split.)
      parameters_as_curves(fixed);
      int count = 0;
      for (TopExp_Explorer x(fixed, TopAbs_FACE); x.More(); x.Next()) {
        ++count;
      }
      const bool in_pieces = count == 1 && seam_in_pieces(fixed);
      if (count != 1 || in_pieces || seam_off_the_torus_seams(fixed)) {
        if (import_trace_on()) {
          std::fprintf(stderr, "geometry: a face's seam in pieces stays: made anew it %s\n",
                       count != 1  ? "is not one face"
                       : in_pieces ? "has its seam in pieces still"
                                   : "has its seams off the torus's own");
        }
        continue;
      }
      context->Replace(forward, fixed);
      any = true;
    } catch (const Standard_Failure&) {
    }
  }
  if (!any) {
    return body;
  }
  const ShapePtr seamed = reshaped(*body, *own, context, {}, curves_before);
  return seamed ? seamed : body;
}

// (mitcad#6506) Which of the groups `joined` (reshaped) a result that is not
// valid is to be blamed on, by what the checker refuses in the faces it
// changed (refused_where_changed): a group whose own face is refused, and a
// group that alone has the edge, vertex or wire refused in a face beside it,
// alone has both ends of such an edge, or alone lies along a face refused
// without a part of it to name. None marked where the findings point at no
// one group (a wire along several of them, an edge away from all).
std::vector<char> groups_at_fault(const TopoDS_Shape& result, const ShapeMap& unchanged, const Shape& own,
                                  const std::vector<std::vector<int>>& joined,
                                  const occ::handle<BRepTools_History>& history) {
  std::vector<char> at_fault(joined.size(), 0);
  static constexpr int kSeveral = -1;
  NCollection_DataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher> faces;
  NCollection_DataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher> parts;
  for (std::size_t g = 0; g < joined.size(); ++g) {
    if (joined[g].empty()) {
      continue;
    }
    const int group = static_cast<int>(g);
    for (const TopoDS_Shape& image : history->Modified(own.face(joined[g].front()))) {
      if (!faces.IsBound(image)) {
        faces.Bind(image, group);
      }
      ShapeMap of;
      TopExp::MapShapes(image, TopAbs_EDGE, of);
      TopExp::MapShapes(image, TopAbs_VERTEX, of);
      for (int i = 1; i <= of.Extent(); ++i) {
        if (int* owner = parts.ChangeSeek(of(i))) {
          *owner = *owner == group ? group : kSeveral;
        } else {
          parts.Bind(of(i), group);
        }
      }
    }
  }
  for (const RefusedFace& refused : refused_where_changed(result, unchanged)) {
    if (const int* group = faces.Seek(refused.face)) {
      at_fault[static_cast<std::size_t>(*group)] = 1;
      continue;
    }
    // The groups with sub-shapes of one kind of `of`; kSeveral stands for a
    // sub-shape no group has, too, where `all` of them are asked for.
    const auto owners = [&parts](const TopoDS_Shape& of, TopAbs_ShapeEnum kind, bool all) {
      std::set<int> found;
      for (TopExp_Explorer x(of, kind); x.More(); x.Next()) {
        if (const int* owner = parts.Seek(x.Current())) {
          found.insert(*owner);
        } else if (all) {
          found.insert(kSeveral);
        }
      }
      return found;
    };
    const auto blame = [&at_fault](const std::set<int>& found) {
      if (found.size() == 1 && *found.begin() != kSeveral) {
        at_fault[static_cast<std::size_t>(*found.begin())] = 1;
      }
    };
    if (refused.parts.empty()) {
      blame(owners(refused.face, TopAbs_VERTEX, false));
    }
    for (const TopoDS_Shape& part : refused.parts) {
      if (part.ShapeType() == TopAbs_WIRE) {
        blame(owners(part, TopAbs_EDGE, false));
      } else if (const int* owner = parts.Seek(part)) {
        blame({*owner});
      } else if (part.ShapeType() == TopAbs_EDGE) {
        blame(owners(part, TopAbs_VERTEX, true));
      }
    }
  }
  return at_fault;
}

// `own` (a working copy of `body`) with `context`'s replacements applied
// (with_single_seams, joined_bands), the faces they changed (the new faces,
// the neighbours whose rims a new seam split) healed, the rims' edges joined
// again where they now run between the same two faces, and named: each
// group of `joined` (indices of `own`'s faces that the replacements made one
// face: its first replaced, the others removed) gives that face all its
// faces' names. Null where the result is not valid where it changed.
// `curves_before` holds `own`'s faces with their edges' curves on them as
// the copy was made (mitcad#5052): the healing before and here and the
// merge of the rims' edges write such curves in place, also on faces they
// leave as they were, and only the faces whose curves are still as they
// were are passed by in the check (FaceCurves).
// With `at_fault` a result that is not valid says there which groups of
// `joined` the checker blames (groups_at_fault, mitcad#6506).
ShapePtr reshaped(const Shape& body, const Shape& own, const occ::handle<ShapeBuild_ReShape>& context,
                  const std::vector<std::vector<int>>& joined, const FaceCurves& curves_before,
                  std::vector<char>* at_fault) {
  const TopoDS_Shape applied = context->Apply(own.occt());
  ShapeMap kept;
  TopExp::MapShapes(own.occt(), TopAbs_FACE, kept);
  // The faces it changed (the seamed ones, the neighbours whose rims it
  // split) healed again: their edges' curves on them and parameters.
  const occ::handle<ShapeBuild_ReShape> healing = new ShapeBuild_ReShape();
  for (TopExp_Explorer y(applied, TopAbs_FACE); y.More(); y.Next()) {
    if (kept.Contains(y.Current())) {
      continue;
    }
    try {
      OCC_CATCH_SIGNALS
      ShapeFix_Face fix(TopoDS::Face(y.Current()));
      fix.SetContext(healing);
      fix.Perform();
      if (!fix.Face().IsSame(y.Current())) {
        healing->Replace(y.Current(), fix.Face());
      }
    } catch (const Standard_Failure&) {
    }
  }
  const TopoDS_Shape healed = healing->Apply(applied);
  // (Edges the healing left with their curves on the faces at parameters of
  // their own, which made a body that was valid before it invalid: a disc's
  // side in two sectors made one face beside a wider body, mitcad#6209.)
  for (TopExp_Explorer y(healed, TopAbs_FACE); y.More(); y.Next()) {
    if (!kept.Contains(y.Current())) {
      parameters_as_curves(y.Current());
    }
  }
  const occ::handle<BRepTools_History> history = context->History();
  history->Merge(healing->History());
  // (The rims' edges joined again where their old seams met them: OCCT's
  // merge on edges, at the vertices of the faces changed only.)
  ShapeMap free_vertices;
  for (TopExp_Explorer y(healed, TopAbs_FACE); y.More(); y.Next()) {
    if (!kept.Contains(y.Current())) {
      TopExp::MapShapes(y.Current(), TopAbs_VERTEX, free_vertices);
    }
  }
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> keep;
  for (TopExp_Explorer y(healed, TopAbs_VERTEX); y.More(); y.Next()) {
    if (!free_vertices.Contains(y.Current())) {
      keep.Add(y.Current());
    }
  }
  ShapeUpgrade_UnifySameDomain rims(healed, true, false, false);
  rims.KeepShapes(keep);
  rims.SetSafeInputMode(true);
  rims.Build();
  const TopoDS_Shape result = rims.Shape();
  if (!rims.History().IsNull()) {
    history->Merge(rims.History());
  }
  ShapeMap unchanged;
  curves_before.add_kept(unchanged);
  if (result.IsNull() || !is_valid_where_changed(result, unchanged)) {
    // (mitcad#6194: what the checker found, and at which stage first.)
    if (import_trace_on()) {
      const std::pair<const char*, TopoDS_Shape> stages[] = {
          {"replaced", applied}, {"healed", healed}, {"rims joined", result}};
      for (const auto& [stage, shape] : stages) {
        const std::optional<CheckFinding> finding = shape.IsNull() ? std::nullopt : check_finding(shape);
        std::fprintf(stderr, "geometry: faces made anew, %s: %s\n", stage,
                     shape.IsNull() ? "no shape" : (finding ? finding->text.c_str() : "valid"));
      }
    }
    if (at_fault != nullptr && !result.IsNull()) {
      *at_fault = groups_at_fault(result, unchanged, own, joined, history);
    }
    return nullptr;
  }
  FaceNamer namer(result);
  std::vector<int> pieces;
  for (const std::vector<int>& group : joined) {
    pieces.insert(pieces.end(), group.begin(), group.end());
  }
  namer.carry(*history, own, pieces);
  for (const std::vector<int>& group : joined) {
    if (group.empty()) {
      continue;
    }
    for (const TopoDS_Shape& image : history->Modified(own.face(group.front()))) {
      if (!namer.contains(image)) {
        continue;
      }
      for (const int f : group) {
        namer.add(image, own.face_names(f), -1);
      }
    }
  }
  namer.set_unified(body.unified());
  const ShapePtr made = namer.shape();
  made->copy_notes(body);
  if (body.checked_valid().value_or(false)) {
    made->set_checked_valid(true);
  }
  return made;
}

ShapePtr reshaped(const Shape& body, const Shape& own, const occ::handle<ShapeBuild_ReShape>& context,
                  const std::vector<std::vector<int>>& joined, const FaceCurves& curves_before) {
  return reshaped(body, own, context, joined, curves_before, nullptr);
}

// (mitcad#4611) Bands on one cylinder tiled by pieces among which a face
// winds round the axis: a coil cut's groove bottom, its turns cut apart by
// a later bore's seam, and the bore's wall on the same cylinder between
// them. same_surface_groups leaves such groups apart (a thread's turns stay
// faces of their own), and OCCT's face merge makes an invalid body of
// strips over several periods. Here the band is one face made anew from
// the pieces' outer edges.

// How far round the cylinder's axis (`frame`, radius `radius`) an edge runs
// the way it is oriented (radians, signed: positive the way the frame
// turns).
double sweep_round(const TopoDS_Edge& edge, const gp_Ax3& frame, double radius) {
  const BRepAdaptor_Curve curve(edge);
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  // (Steps of at most a quarter radian: the angle a step turns is at most
  // its length over the radius.)
  const double length = GCPnts_AbscissaPoint::Length(curve);
  const int steps = static_cast<int>(std::clamp(std::ceil(length / (0.25 * radius)), 16.0, 100000.0));
  const gp_Vec x(frame.XDirection());
  const gp_Vec y(frame.YDirection());
  const auto angle = [&](double t) {
    const gp_Vec from(frame.Location(), curve.Value(t));
    return std::atan2(from.Dot(y), from.Dot(x));
  };
  double total = 0.0;
  double previous = angle(first);
  for (int i = 1; i <= steps; ++i) {
    const double a = angle(first + (last - first) * static_cast<double>(i) / static_cast<double>(steps));
    double step = a - previous;
    step -= kTurn * std::round(step / kTurn);
    total += step;
    previous = a;
  }
  return edge.Orientation() == TopAbs_REVERSED ? -total : total;
}

// The axis frame of a band's surface (band_groups) and the least distance
// of its points from the axis, which sweep_round's steps need: a
// cylinder's radius, a torus's major radius less its minor one. None for
// other surfaces, and for a torus that reaches its axis (mitcad#5255).
std::optional<std::pair<gp_Ax3, double>> band_axis(const BRepAdaptor_Surface& surface) {
  if (surface.GetType() == GeomAbs_Cylinder) {
    const gp_Cylinder cylinder = surface.Cylinder();
    return std::make_pair(cylinder.Position(), cylinder.Radius());
  }
  if (surface.GetType() == GeomAbs_Torus) {
    const gp_Torus torus = surface.Torus();
    const double nearest = torus.MajorRadius() - torus.MinorRadius();
    if (nearest > kOneSurface) {
      return std::make_pair(torus.Position(), nearest);
    }
  }
  return std::nullopt;
}

// Whether a face is closed round its surface's axis: a whole turn of it
// with its seam, as each of the two quarter tori is that a full round on a
// lip round an axis leaves where the merge keeps them apart (mitcad#5255).
bool closed_round(const TopoDS_Face& face) {
  const auto [turn, seam] = turn_of(face);
  return seam && turn > kTurn - kOneSurfaceAngle;
}

// The groups of the body's faces on one cylinder or torus
// (one_elementary_surface) that meet along edges, face the same way there,
// and hold a face winding round the axis (winds_round; on a torus, a face
// closed round it, closed_round, mitcad#5255); with `kept`, only the groups
// holding a face not among it.
std::vector<std::vector<int>> band_groups(const Shape& body, const ShapeMap* kept) {
  const auto count = static_cast<std::size_t>(body.face_count());
  std::vector<occ::handle<BRepAdaptor_Surface>> surfaces(count);
  std::vector<char> cylinder(count, 0);
  bool any_changed = false;
  for (std::size_t f = 0; f < count; ++f) {
    const TopoDS_Face& face = body.face(static_cast<int>(f));
    surfaces[f] = new BRepAdaptor_Surface(face, false);
    cylinder[f] = band_axis(*surfaces[f]) ? 1 : 0;
    any_changed = any_changed || (cylinder[f] != 0 && (kept == nullptr || !kept->Contains(face)));
  }
  if (!any_changed) {
    return {};
  }
  std::vector<int> parent(count);
  for (std::size_t i = 0; i < count; ++i) {
    parent[i] = static_cast<int>(i);
  }
  const auto root = [&parent](int f) {
    while (parent[static_cast<std::size_t>(f)] != f) {
      parent[static_cast<std::size_t>(f)] = parent[static_cast<std::size_t>(parent[static_cast<std::size_t>(f)])];
      f = parent[static_cast<std::size_t>(f)];
    }
    return f;
  };
  AncestorMap edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  for (int i = 1; i <= edge_faces.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edge_faces.FindKey(i));
    const NCollection_List<TopoDS_Shape>& faces = edge_faces.FindFromIndex(i);
    if (faces.Extent() != 2 || BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const TopoDS_Face& fa = TopoDS::Face(faces.First());
    const TopoDS_Face& fb = TopoDS::Face(faces.Last());
    const int a = body.face_index(fa);
    const int b = body.face_index(fb);
    if (a < 0 || b < 0 || a == b || cylinder[static_cast<std::size_t>(a)] == 0 ||
        cylinder[static_cast<std::size_t>(b)] == 0) {
      continue;
    }
    const BRepAdaptor_Surface& sa = *surfaces[static_cast<std::size_t>(a)];
    const BRepAdaptor_Surface& sb = *surfaces[static_cast<std::size_t>(b)];
    if (!one_elementary_surface(sa, sb)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    const std::optional<gp_Dir> na = normal_at(fa, sa, middle);
    const std::optional<gp_Dir> nb = normal_at(fb, sb, middle);
    if (!na || !nb || na->Dot(*nb) < 0.5) {
      continue;
    }
    parent[static_cast<std::size_t>(root(a))] = root(b);
  }
  std::map<int, std::vector<int>> by_root;
  for (std::size_t f = 0; f < count; ++f) {
    if (cylinder[f] != 0) {
      by_root[root(static_cast<int>(f))].push_back(static_cast<int>(f));
    }
  }
  std::vector<std::vector<int>> groups;
  for (auto& entry : by_root) {
    const std::vector<int>& faces = entry.second;
    if (faces.size() < 2) {
      continue;
    }
    if (kept != nullptr && std::all_of(faces.begin(), faces.end(), [&](int f) { return kept->Contains(body.face(f)); })) {
      continue;
    }
    if (std::none_of(faces.begin(), faces.end(), [&](int f) {
          return surfaces[static_cast<std::size_t>(f)]->GetType() == GeomAbs_Torus ? closed_round(body.face(f))
                                                                                   : winds_round(body.face(f));
        })) {
      continue;
    }
    groups.push_back(std::move(entry.second));
  }
  return groups;
}

// The outer edges of the faces `group` (band_groups) of `shape` in loops,
// and the pieces' area: the edges of one piece only (the seams inside
// pieces left out), each oriented as its piece runs round it on the first
// piece's surface (a piece on a cylinder of the other hand, its normal the
// other way, the other way round). None where they tile neither a band round
// the cylinder's (or torus's, mitcad#5255) axis (two loops that each go once
// round the axis, and any
// others, holes, none) nor a patch of it (mitcad#4692: no loop goes round
// the axis, the pieces' region not closed round it, as a coil's side that
// runs into a later cut's wall over part of a turn); `why` then says why
// (for the trace).
struct BandLoops {
  std::vector<TopoDS_Shape> wires;
  // (A patch: no loop goes round the axis.)
  bool patch = false;
};

std::optional<BandLoops> band_loops(const Shape& shape, const std::vector<int>& group, std::string& why) {
  // (A cylinder's or a torus's axis, mitcad#5255.)
  const std::optional<std::pair<gp_Ax3, double>> axis =
      band_axis(BRepAdaptor_Surface(shape.face(group.front()), false));
  if (!axis) {
    why = "no axis to go round";
    return std::nullopt;
  }
  const gp_Ax3& frame = axis->first;
  BandLoops band;
  NCollection_DataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher> uses;
  for (const int f : group) {
    const TopoDS_Face forward = TopoDS::Face(shape.face(f).Oriented(TopAbs_FORWARD));
    for (TopExp_Explorer x(forward, TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
      if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, forward)) {
        continue;
      }
      if (int* n = uses.ChangeSeek(edge)) {
        ++*n;
      } else {
        uses.Bind(edge, 1);
      }
    }
  }
  const occ::handle<NCollection_HSequence<TopoDS_Shape>> outer = new NCollection_HSequence<TopoDS_Shape>();
  NCollection_DataMap<TopoDS_Shape, TopAbs_Orientation, TopTools_ShapeMapHasher> way;
  for (const int f : group) {
    const TopoDS_Face forward = TopoDS::Face(shape.face(f).Oriented(TopAbs_FORWARD));
    const std::optional<std::pair<gp_Ax3, double>> own = band_axis(BRepAdaptor_Surface(forward, false));
    if (!own) {
      why = "a piece has no axis to go round";
      return std::nullopt;
    }
    const bool flip = own->first.Direct() != frame.Direct();
    for (TopExp_Explorer x(forward, TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
      const int* n = uses.Seek(edge);
      if (n == nullptr || *n != 1) {
        continue;
      }
      const TopoDS_Shape oriented = flip ? edge.Reversed() : TopoDS_Shape(edge);
      outer->Append(oriented);
      way.Bind(oriented, oriented.Orientation());
    }
  }
  if (outer->IsEmpty()) {
    why = "no outer edges";
    return std::nullopt;
  }
  const occ::handle<NCollection_HSequence<TopoDS_Shape>> loops =
      ShapeAnalysis_FreeBounds::ConnectEdgesToWires(outer, Precision::Confusion(), true);
  int rims = 0;
  // (How far each loop runs round the axis, for the trace.)
  std::string travels;
  for (const TopoDS_Shape& loop : *loops) {
    // (A loop the connection took the other way round turned back. The
    // iterator gives the edges as the wire, turned or not, takes them.)
    TopoDS_Shape wire = loop;
    TopoDS_Iterator first(loop);
    if (first.More()) {
      const TopAbs_Orientation* given = way.Seek(first.Value());
      if (given != nullptr && *given != first.Value().Orientation()) {
        wire.Reverse();
      }
    }
    if (!BRep_Tool::IsClosed(wire)) {
      why = "an outer loop is open";
      return std::nullopt;
    }
    double turned = 0.0;
    double travelled = 0.0;
    for (TopoDS_Iterator e(wire); e.More(); e.Next()) {
      const double sweep = sweep_round(TopoDS::Edge(e.Value()), frame, axis->second);
      turned += sweep;
      travelled += std::abs(sweep);
    }
    const double turns = std::abs(turned) / kTurn;
    travels += (travels.empty() ? "" : ", ") + std::to_string(travelled / kTurn);
    if (std::abs(turns - 1.0) < 1.0e-3) {
      // (A rim that runs round and back again, along a turn of a groove
      // up and down: the face beyond it would wind round the axis.)
      if (travelled > 2.0 * kTurn) {
        why = "a rim runs " + std::to_string(travelled / kTurn) + " turns round the axis and back";
        return std::nullopt;
      }
      ++rims;
    } else if (turns > 1.0e-3) {
      why = "an outer loop goes round the axis " + std::to_string(turns) + " times";
      return std::nullopt;
    }
    band.wires.push_back(wire);
  }
  if (rims != 2 && rims != 0) {
    why = std::to_string(rims) + " outer loops go round the axis";
    return std::nullopt;
  }
  band.patch = rims == 0;
  if (band.patch) {
    why = std::to_string(band.wires.size()) + " outer loops, none round the axis (running " + travels + " turns)";
  }
  return band;
}

// `body` with the faces `group` (band_groups) one face, where they tile a
// band round the cylinder's axis (band_loops). The face is made on the
// first piece's surface from the outer loops, its seam put in by OCCT's
// shape healing (the rims' edges split where it crosses them), and taken
// only where it is one face closed round the axis, runs one turn of it, and
// has the pieces' area (band_area_matches: within 1e-6 of it or within a
// strip of the import's geometric tolerance along the outer edges,
// mitcad#5334). Pieces that tile a patch of the
// cylinder instead (mitcad#4692: no outer loop goes round the axis) are
// made one face the same way, taken only where it has no seam (it may run
// more than a turn of the axis, as the coil's side does) and has the
// pieces' area; but a modelled thread's turns (a piece named as a thread's)
// stay faces of their own, as the thread makes them. Null where the pieces
// are no such band or patch or the body would not be valid; `why` then says
// why (for the trace), or what the joined pieces were.
// (mitcad#5255) A band on a torus too: a full round of a lip round an axis,
// the lip as thick as twice the radius, is two quarter tori, each closed
// round the axis, that meet along the circle where the lip's end face was
// used up. Where that circle is the torus's own seam the other way (its
// outer equator, on a lip reaching outwards), OCCT's merge leaves them
// apart even with the closed faces cut in two first; the files store one
// half torus. The
// healing puts the seam in and takes the torus's side from the rims'
// directions (ShapeFix_Face::FixMissingSeam), so that the half torus that
// crosses that seam is the face made; the area check above keeps the
// pieces apart where it took the other half.
// (That is band_joined, below; its three steps, which bands_joined takes for
// many bands at once, mitcad#6506: whether the pieces may be a band or
// patch, may_be_band; the face made of them on a working copy, band_face;
// and the body with it, reshaped.)

// Whether the faces `group` of `body` may be made one face (band_joined);
// `why` says why not.
// (Looked at on the body first: no copy of a body of many faces for the
// turns of a thread, whose outer loop goes round the axis no time.)
bool may_be_band(const Shape& body, const std::vector<int>& group, std::string& why) {
  const std::optional<BandLoops> found = band_loops(body, group, why);
  if (!found) {
    return false;
  }
  if (found->patch && std::any_of(group.begin(), group.end(), [&body](int f) {
        const NameList& names = body.face_names(f);
        return std::any_of(names.begin(), names.end(), thread_piece_name);
      })) {
    why = "a thread's turns stay faces of their own";
    return false;
  }
  return true;
}

// Makes the faces `group` of `own`, a working copy, one face in `context`
// (band_joined). False where they do not make one: `why` then says why, and
// the healing may have left its changes in `own` and `context`, which are
// not to be used any more.
bool band_face(const Shape& own, const std::vector<int>& group, const occ::handle<ShapeBuild_ReShape>& context,
               std::string& why) {
  const std::optional<BandLoops> band = band_loops(own, group, why);
  if (!band) {
    return false;
  }
  double pieces_area = 0.0;
  for (const int f : group) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(own.face(f), props);
    pieces_area += std::abs(props.Mass());
  }
  const TopoDS_Face reference = TopoDS::Face(own.face(group.front()).Oriented(TopAbs_FORWARD));
  TopoDS_Face bare;
  TopLoc_Location location;
  BRep_Builder builder;
  builder.MakeFace(bare, BRep_Tool::Surface(reference, location), location, BRep_Tool::Tolerance(reference));
  for (const TopoDS_Shape& wire : band->wires) {
    builder.Add(bare, wire);
  }
  TopoDS_Face fixed;
  try {
    OCC_CATCH_SIGNALS
    ShapeFix_Face fix(bare);
    fix.SetContext(context);
    fix.Perform();
    // (One face: not split by the healing. The result as the context holds
    // it, which is what the body gets: fix.Face() is still the face from
    // before the healing gives a torus without an outer boundary its natural
    // one, so the checks below looked at another face, mitcad#6103.)
    const TopoDS_Shape result = fix.Result();
    if (!result.IsNull() && result.ShapeType() == TopAbs_FACE) {
      fixed = TopoDS::Face(result);
    }
    for (TopExp_Explorer y(fixed, TopAbs_EDGE); y.More(); y.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(y.Current());
      if (!BRep_Tool::Degenerated(edge) && (!BRep_Tool::SameRange(edge) || !BRep_Tool::SameParameter(edge))) {
        BRepLib::SameRange(edge);
        builder.SameParameter(edge, false);
        BRepLib::SameParameter(edge, BRep_Tool::Tolerance(edge));
      }
    }
  } catch (const Standard_Failure&) {
    why = "the healing failed";
    return false;
  }
  if (fixed.IsNull()) {
    why = "the healing made no single face";
    return false;
  }
  const auto [turn, seam] = turn_of(fixed);
  if (band->patch) {
    if (seam) {
      why = "the healing closed the patch round the axis";
      return false;
    }
  } else if (!seam || turn > kTurn + 1.0e-7) {
    why = seam ? "the face runs more than one turn" : "the face has no seam";
    return false;
  }
  GProp_GProps props;
  BRepGProp::SurfaceProperties(fixed, props);
  double outer_length = 0.0;
  for (const TopoDS_Shape& wire : band->wires) {
    for (TopExp_Explorer e(wire, TopAbs_EDGE); e.More(); e.Next()) {
      if (!BRep_Tool::Degenerated(TopoDS::Edge(e.Current()))) {
        GProp_GProps line;
        BRepGProp::LinearProperties(e.Current(), line);
        outer_length += line.Mass();
      }
    }
  }
  if (!band_area_matches(props.Mass(), pieces_area, outer_length)) {
    char text[240];
    std::snprintf(text, sizeof text,
                  "the face's area %.6f is not the pieces' %.6f (%.3g mm2 apart, %.3g mm along its %.6g mm of outer "
                  "edges; within %g mm)",
                  props.Mass(), pieces_area, std::abs(props.Mass() - pieces_area),
                  outer_length > 0.0 ? std::abs(props.Mass() - pieces_area) / outer_length : -1.0, outer_length,
                  kBandAreaReach);
    why = text;
    return false;
  }
  context->Replace(reference, fixed);
  for (std::size_t i = 1; i < group.size(); ++i) {
    context->Remove(own.face(group[i]));
  }
  return true;
}

ShapePtr band_joined(const Shape& body, const std::vector<int>& group, std::string& why) {
  if (!may_be_band(body, group, why)) {
    return nullptr;
  }
  const ShapePtr own = working_copy(body);
  own_pcurves(own->occt());
  // (mitcad#5052) Before the healing in band_face, which writes edges'
  // curves in place, also on the neighbours it leaves as they were
  // (reshaped).
  const FaceCurves curves_before(own->occt());
  const occ::handle<ShapeBuild_ReShape> context = new ShapeBuild_ReShape();
  if (!band_face(*own, group, context, why)) {
    return nullptr;
  }
  const ShapePtr made = reshaped(body, *own, context, {group}, curves_before);
  if (!made) {
    why = "the body would not be valid";
  }
  return made;
}

// (mitcad#6506) The work of bands_joined so far (band_join_counts).
std::atomic<std::size_t> g_bands_tried{0};
std::atomic<std::size_t> g_band_passes{0};

// One band of bands_joined: the body's faces it is made of and what became
// of it. Open: not decided, to be tried again.
struct BandTry {
  enum class End { Open, Joined, Left };
  std::vector<int> faces;
  End end = End::Open;
  std::string why;
};

// (mitcad#6506) band_joined for many bands of one body at once: the open
// ones of `tries` made one face each on one copy of the body, which is
// healed, checked and named once. Band by band each took a copy, the merge
// of the edges and the check of the whole body: rebuilding a stairs whose
// steps are grates of flat bars and round rods took three times as long.
// The faces are the ones band_joined makes: each is made from its own outer
// edges, and bands that share an edge are not made together (the later one
// stays open). A band that makes no face, or that the checker blames for a
// body that is not valid, is left (its `why`), and the others are made again
// on a new copy, without what its healing changed. Null with bands still
// open where the body is not valid and the findings blame no band: the
// caller then tries fewer at once.
ShapePtr bands_joined(const Shape& body, std::vector<BandTry>& tries) {
  const auto leave = [](BandTry& band, const char* why) {
    band.end = BandTry::End::Left;
    if (why != nullptr) {
      band.why = why;
    }
  };
  for (BandTry& band : tries) {
    if (band.end != BandTry::End::Open) {
      continue;
    }
    try {
      if (!may_be_band(body, band.faces, band.why)) {
        leave(band, nullptr);
      }
    } catch (const Standard_Failure&) {
      leave(band, "the join failed");
    }
  }
  const auto open = [](const BandTry& band) { return band.end == BandTry::End::Open; };
  while (std::any_of(tries.begin(), tries.end(), open)) {
    const ShapePtr own = working_copy(body);
    own_pcurves(own->occt());
    // (mitcad#5052: before the healing, as in band_joined.)
    const FaceCurves curves_before(own->occt());
    const occ::handle<ShapeBuild_ReShape> context = new ShapeBuild_ReShape();
    std::vector<std::size_t> taken;
    std::vector<std::vector<int>> groups;
    ShapeMap used;
    bool failed = false;
    for (std::size_t i = 0; i < tries.size(); ++i) {
      BandTry& band = tries[i];
      if (!open(band)) {
        continue;
      }
      ShapeMap edges;
      for (const int f : band.faces) {
        TopExp::MapShapes(own->face(f), TopAbs_EDGE, edges);
      }
      bool shares = false;
      for (int e = 1; e <= edges.Extent() && !shares; ++e) {
        shares = used.Contains(edges(e));
      }
      if (shares) {
        continue;
      }
      try {
        if (!band_face(*own, band.faces, context, band.why)) {
          leave(band, nullptr);
        }
      } catch (const Standard_Failure&) {
        leave(band, "the join failed");
      }
      if (!open(band)) {
        failed = true;
        continue;
      }
      for (int e = 1; e <= edges.Extent(); ++e) {
        used.Add(edges(e));
      }
      taken.push_back(i);
      groups.push_back(band.faces);
    }
    if (failed) {
      continue;
    }
    ++g_band_passes;
    std::vector<char> at_fault;
    const ShapePtr made = reshaped(body, *own, context, groups, curves_before, &at_fault);
    if (made) {
      for (const std::size_t i : taken) {
        tries[i].end = BandTry::End::Joined;
      }
      return made;
    }
    bool blamed = false;
    for (std::size_t k = 0; k < taken.size(); ++k) {
      if (taken.size() == 1 || (k < at_fault.size() && at_fault[k] != 0)) {
        leave(tries[taken[k]], "the body would not be valid");
        blamed = true;
      }
    }
    if (!blamed) {
      return nullptr;
    }
  }
  return nullptr;
}

// `body` with every band of band_groups that band_joined makes one face so;
// with `kept` (join_same_surfaces_near) only the bands holding a face not
// among it. `body` itself where none is.
// (Under the import's trace, mitcad#4692: two faces on pieces of one
// B-spline surface that meet along an edge and face the same way, which the
// join of faces on one surface leaves apart, by their areas; with `kept`
// only pairs holding a face not among it.)
void trace_spline_pieces(const Shape& body, const ShapeMap* kept) {
  AncestorMap edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  std::set<std::pair<int, int>> told;
  for (int i = 1; i <= edge_faces.Extent(); ++i) {
    const NCollection_List<TopoDS_Shape>& faces = edge_faces.FindFromIndex(i);
    if (faces.Extent() != 2) {
      continue;
    }
    const TopoDS_Face& fa = TopoDS::Face(faces.First());
    const TopoDS_Face& fb = TopoDS::Face(faces.Last());
    const int a = body.face_index(fa);
    const int b = body.face_index(fb);
    if (a < 0 || b < 0 || a == b || fa.Orientation() != fb.Orientation() ||
        (kept != nullptr && kept->Contains(fa) && kept->Contains(fb))) {
      continue;
    }
    TopLoc_Location la;
    TopLoc_Location lb;
    const auto sa = occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(fa, la));
    const auto sb = occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(fb, lb));
    if (sa.IsNull() || sb.IsNull() || !la.IsEqual(lb) || !same_surface(sa, sb) ||
        !told.insert({std::min(a, b), std::max(a, b)}).second) {
      continue;
    }
    GProp_GProps pa;
    GProp_GProps pb;
    BRepGProp::SurfaceProperties(fa, pa);
    BRepGProp::SurfaceProperties(fb, pb);
    std::fprintf(stderr, "geometry: two pieces of one B-spline surface left apart (%s), areas %.3f and %.3f\n",
                 sa == sb ? "one surface" : "copies of one", pa.Mass(), pb.Mass());
  }
}

ShapePtr joined_bands(const ShapePtr& body, const ShapeMap* kept) {
  if (!body || body->face_count() < 3) {
    return body;
  }
  if (import_trace_on()) {
    trace_spline_pieces(*body, kept);
  }
  ShapePtr current = body;
  const ShapeMap* near = kept;
  // (The bands tried and left, by their faces' names: each band is tried
  // once, the bands found again on the body after each join.)
  std::set<std::vector<std::string>> left;
  for (bool again = true; again;) {
    again = false;
    for (const std::vector<int>& group : band_groups(*current, near)) {
      std::vector<std::string> names;
      for (const int f : group) {
        const NameList& own = current->face_names(f);
        names.insert(names.end(), own.begin(), own.end());
      }
      std::sort(names.begin(), names.end());
      if (left.count(names) != 0) {
        continue;
      }
      std::string why;
      ShapePtr made;
      try {
        made = band_joined(*current, group, why);
      } catch (const Standard_Failure&) {
        why = "the join failed";
      }
      if (import_trace_on()) {
        // (A patch joined says so, its loops after the join's "; ". A band
        // on a torus with its two radii, mitcad#5255.)
        const BRepAdaptor_Surface first(current->face(group.front()), false);
        char on[96];
        if (first.GetType() == GeomAbs_Torus) {
          std::snprintf(on, sizeof on, "a torus of radii %.6g and %.6g", first.Torus().MajorRadius(),
                        first.Torus().MinorRadius());
        } else {
          std::snprintf(on, sizeof on, "a cylinder of radius %.6g", first.Cylinder().Radius());
        }
        std::fprintf(stderr, "geometry: a band of %zu faces on %s %s%s%s\n", group.size(), on,
                     made ? "joined into one face" : "left apart: ", made && !why.empty() ? "; " : "", why.c_str());
      }
      if (made) {
        current = made;
        // (The joined body is a copy: none of its faces are `kept`'s.)
        near = nullptr;
        again = true;
        break;
      }
      left.insert(std::move(names));
    }
  }
  return current;
}

ShapePtr joined_on_surfaces(const ShapePtr& body, const ShapeMap* kept = nullptr, JoinNearCounts* counts = nullptr);

} // namespace

BandJoinCounts band_join_counts() { return {g_bands_tried.load(), g_band_passes.load()}; }

namespace {

// What `join` makes of `body`, or `body` itself where an allocation failed in
// it (W-1024): the body stands without the join, its edges between the faces
// of one surface left as they are, and a joined one could miss a part.
template <class Join>
ShapePtr or_unjoined(const ShapePtr& body, Join&& join) {
  ShapePtr joined;
  const bool done = done_without_failed_allocation([&] {
    fail_occt_allocation_if_asked("face join");
    joined = join();
  });
  if (!done && import_trace_on()) {
    std::fprintf(stderr, "geometry: an allocation failed in the join of faces on one surface: the body stays as it was\n");
  }
  return done ? joined : body;
}

} // namespace

ShapePtr join_same_surfaces(const ShapePtr& body) {
  if (!body || body->face_count() < 2) {
    return body;
  }
  return or_unjoined(body, [&] { return with_single_seams(joined_bands(joined_on_surfaces(body), nullptr)); });
}

ShapePtr join_same_surfaces_near(const ShapePtr& body, const ShapeMap& kept, JoinNearCounts* counts) {
  if (counts != nullptr) {
    *counts = JoinNearCounts{};
  }
  if (!body || body->face_count() < 2) {
    return body;
  }
  // (A join works on a copy of the body, none of whose faces are `kept`'s:
  // its bands and seams are then looked at over the whole body, as
  // join_same_surfaces does, the time of the join over it spent already.)
  return or_unjoined(body, [&] {
    const ShapePtr joined = joined_on_surfaces(body, &kept, counts);
    const ShapePtr banded = joined_bands(joined, joined == body ? &kept : nullptr);
    return with_single_seams(banded, banded == body ? &kept : nullptr, counts != nullptr ? &counts->seams : nullptr);
  });
}

namespace {

// joined_on_surfaces for a compound whose parts share nothing: the join on
// the parts that hold faces to join, put back among the others as they
// were (join_same_surfaces_of_parts). Null where the body is no such
// compound, every part has faces to join, or the join did not give each
// part back in its place: the join over the whole body then.
ShapePtr joined_on_surfaces_of_parts(const ShapePtr& body) {
  if (body->occt().ShapeType() != TopAbs_COMPOUND || body->has_open_edge_names()) {
    return nullptr;
  }
  std::vector<TopoDS_Shape> parts;
  // Each face's part.
  std::vector<std::size_t> part_of(static_cast<std::size_t>(body->face_count()), 0);
  ShapeMap earlier;
  for (TopoDS_Iterator it(body->occt()); it.More(); it.Next()) {
    ShapeMap vertices;
    TopExp::MapShapes(it.Value(), TopAbs_VERTEX, vertices);
    if (vertices.IsEmpty()) {
      return nullptr;
    }
    for (int i = 1; i <= vertices.Extent(); ++i) {
      if (earlier.Contains(vertices(i))) {
        return nullptr;
      }
    }
    for (int i = 1; i <= vertices.Extent(); ++i) {
      earlier.Add(vertices(i));
    }
    for (TopExp_Explorer face(it.Value(), TopAbs_FACE); face.More(); face.Next()) {
      const int f = body->face_index(face.Current());
      if (f < 0) {
        return nullptr;
      }
      part_of[static_cast<std::size_t>(f)] = parts.size();
    }
    parts.push_back(it.Value());
  }
  const std::vector<SurfaceGroup> groups = same_surface_groups(*body);
  if (groups.empty()) {
    return body;
  }
  std::vector<char> holds(parts.size(), 0);
  for (const SurfaceGroup& group : groups) {
    for (const int f : group.faces) {
      holds[part_of[static_cast<std::size_t>(f)]] = 1;
    }
  }
  if (std::find(holds.begin(), holds.end(), char{0}) == holds.end()) {
    return nullptr;
  }
  BRep_Builder builder;
  TopoDS_Compound some;
  builder.MakeCompound(some);
  for (std::size_t p = 0; p < parts.size(); ++p) {
    if (holds[p] != 0) {
      builder.Add(some, parts[p]);
    }
  }
  std::vector<Shape::NamedFace> some_names;
  std::vector<Shape::NamedFace> names;
  for (int f = 0; f < body->face_count(); ++f) {
    (holds[part_of[static_cast<std::size_t>(f)]] != 0 ? some_names : names)
        .push_back({body->face(f), body->face_names(f)});
  }
  const ShapePtr holding = std::make_shared<Shape>(some, some_names);
  holding->set_unified(body->unified());
  holding->copy_notes(*body);
  if (body->checked_valid().value_or(false)) {
    holding->set_checked_valid(true);
  }
  const ShapePtr joined = joined_on_surfaces(holding);
  if (joined == holding) {
    return body;
  }
  if (joined->occt().ShapeType() != TopAbs_COMPOUND) {
    return nullptr;
  }
  TopoDS_Compound all;
  builder.MakeCompound(all);
  TopoDS_Iterator made(joined->occt());
  for (std::size_t p = 0; p < parts.size(); ++p) {
    if (holds[p] == 0) {
      builder.Add(all, parts[p]);
      continue;
    }
    if (!made.More() || made.Value().ShapeType() != parts[p].ShapeType()) {
      return nullptr;
    }
    builder.Add(all, made.Value());
    made.Next();
  }
  if (made.More()) {
    return nullptr;
  }
  for (int f = 0; f < joined->face_count(); ++f) {
    names.push_back({joined->face(f), joined->face_names(f)});
  }
  const ShapePtr result = std::make_shared<Shape>(all, names);
  result->set_unified(joined->unified());
  result->copy_notes(*joined);
  if (joined->checked_valid().value_or(false)) {
    result->set_checked_valid(true);
  }
  return result;
}

} // namespace

ShapePtr join_same_surfaces_of_parts(const ShapePtr& body) {
  if (!body || body->face_count() < 2) {
    return body;
  }
  return or_unjoined(body, [&] {
    const ShapePtr joined = joined_on_surfaces_of_parts(body);
    return joined ? with_single_seams(joined_bands(joined, nullptr)) : join_same_surfaces(body);
  });
}

namespace {

// The outward normal of a planar face as the body uses it (its plane's
// normal, reversed where the face is).
gp_Dir outward_normal(const TopoDS_Face& face) {
  gp_Dir normal = BRepAdaptor_Surface(face, false).Plane().Axis().Direction();
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  return normal;
}

// Whether the edge's ends and middle lie on the plane within the edge's
// tolerance.
bool lies_on_plane(const TopoDS_Edge& edge, const gp_Pln& plane) {
  const BRepAdaptor_Curve curve(edge);
  const double tolerance = BRep_Tool::Tolerance(edge) + Precision::Confusion();
  for (const double t : {0.0, 0.5, 1.0}) {
    const gp_Pnt p = curve.Value(curve.FirstParameter() + t * (curve.LastParameter() - curve.FirstParameter()));
    if (plane.Distance(p) > tolerance) {
      return false;
    }
  }
  return true;
}

// (mitcad#4111) The one face of a group of planar faces of `own` that
// touching lines keep apart (touching_lines_inside): the group's outline,
// the edges between its faces gone and the touching lines inside it as
// internal edges, on the plane of its first face facing the way the faces
// do. None where the group is not such a group or its outline does not
// chain into closed wires one way only.
std::optional<TopoDS_Face> face_with_touching_lines(const Shape& own, const SurfaceGroup& group,
                                                    const AncestorMap& edge_faces) {
  const TopoDS_Face& first = own.face(group.faces.front());
  if (BRepAdaptor_Surface(first, false).GetType() != GeomAbs_Plane) {
    return std::nullopt;
  }
  const gp_Dir normal = outward_normal(first);
  const gp_Pln reference = BRepAdaptor_Surface(first, false).Plane();
  // Each edge's uses by the group's faces, oriented as the body uses them
  // (round the outward normal).
  struct Use {
    TopoDS_Edge edge;
    int count = 0;
    bool forward = false;
    bool reversed = false;
    bool internal = false;
  };
  std::vector<Use> uses;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> index;
  double tolerance = Precision::Confusion();
  for (const int f : group.faces) {
    const TopoDS_Face& face = own.face(f);
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane || outward_normal(face).Dot(normal) < 1.0 - 1e-9) {
      return std::nullopt;
    }
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(face));
    for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
      if (BRep_Tool::Degenerated(edge)) {
        return std::nullopt;
      }
      const int at = index.Add(edge);
      if (at > static_cast<int>(uses.size())) {
        uses.push_back(Use{edge, 0, false, false, false});
      }
      Use& use = uses[static_cast<std::size_t>(at - 1)];
      ++use.count;
      switch (edge.Orientation()) {
      case TopAbs_FORWARD:
        use.forward = true;
        use.edge = edge;
        break;
      case TopAbs_REVERSED:
        use.reversed = true;
        use.edge = edge;
        break;
      case TopAbs_INTERNAL:
        use.internal = true;
        break;
      default:
        return std::nullopt;
      }
    }
  }
  std::vector<TopoDS_Edge> outline;
  std::vector<TopoDS_Edge> lines;
  bool touching = false;
  for (const Use& use : uses) {
    if (!lies_on_plane(use.edge, reference)) {
      return std::nullopt;
    }
    if (use.internal) {
      if (use.count != 1) {
        return std::nullopt;
      }
      lines.push_back(use.edge);
    } else if (use.count == 1) {
      outline.push_back(use.edge);
    } else if (use.count == 2 && use.forward && use.reversed) {
      // Between two of the group's faces: gone, or a touching line where
      // it bounds faces beyond the group too.
      if (edge_faces.FindFromKey(use.edge).Extent() > 2) {
        lines.push_back(use.edge);
        touching = true;
      }
    } else {
      return std::nullopt;
    }
  }
  if (!touching || outline.empty()) {
    return std::nullopt;
  }
  // The outline's edges chained into closed wires, each edge's end on to
  // the one edge that starts there.
  const auto start_of = [](const TopoDS_Edge& e) { return TopExp::FirstVertex(e, true); };
  const auto end_of = [](const TopoDS_Edge& e) { return TopExp::LastVertex(e, true); };
  std::vector<char> used(outline.size(), 0);
  std::vector<TopoDS_Wire> wires;
  BRep_Builder builder;
  for (std::size_t s = 0; s < outline.size(); ++s) {
    if (used[s] != 0) {
      continue;
    }
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    std::size_t current = s;
    for (;;) {
      used[current] = 1;
      builder.Add(wire, outline[current]);
      const TopoDS_Vertex end = end_of(outline[current]);
      if (end.IsNull()) {
        return std::nullopt;
      }
      std::optional<std::size_t> next;
      int candidates = 0;
      for (std::size_t k = 0; k < outline.size(); ++k) {
        if (used[k] == 0 && start_of(outline[k]).IsSame(end)) {
          ++candidates;
          next = k;
        }
      }
      const bool closes = end.IsSame(start_of(outline[s]));
      if (candidates > 1 || (closes && candidates > 0)) {
        return std::nullopt; // the outline touches itself at the vertex
      }
      if (closes) {
        break;
      }
      if (!next) {
        return std::nullopt; // open
      }
      current = *next;
    }
    wire.Closed(true);
    wires.push_back(wire);
  }
  const occ::handle<Geom_Plane> plane =
      new Geom_Plane(gp_Ax3(reference.Location(), normal, reference.XAxis().Direction()));
  TopoDS_Face merged;
  builder.MakeFace(merged, plane, tolerance);
  for (const TopoDS_Wire& wire : wires) {
    builder.Add(merged, wire);
  }
  for (const TopoDS_Edge& line : lines) {
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    builder.Add(wire, line.Oriented(TopAbs_INTERNAL));
    builder.Add(merged, wire);
  }
  for (TopExp_Explorer x(merged, TopAbs_EDGE); x.More(); x.Next()) {
    BRepLib::BuildPCurveForEdgeOnPlane(TopoDS::Edge(x.Current()), merged);
  }
  return merged;
}

// (mitcad#4111) `body` with each group of faces on one plane that OCCT's
// merge leaves apart because a line where the body touches itself runs
// between them (an edge of more than two faces: two triangular prisms
// joined onto a block, their shared corner on the block's end face, their
// walls touching that face along the corner's line) joined into one face,
// that line kept inside it as an internal edge bounding the walls, as the
// operation itself leaves a line where two bodies touch (boolean.cpp,
// remove_internal_edges). OCCT's merge refuses every face beside such an
// edge (ShapeUpgrade_UnifySameDomain without internal edges allowed, which
// would allow them across every kept edge), so the block's end face and
// the prisms' ends on it stayed three faces with an edge along the block's
// top between them. The joined face holds all their names; the body as it
// was where no group is such or the joined faces would not be valid.
// With `kept` (join_same_surfaces_near) only the groups that hold a face
// not among it.
ShapePtr touching_lines_inside(const ShapePtr& body, const ShapeMap* kept) {
  if (!body || body->face_count() < 2) {
    return body;
  }
  AncestorMap edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body->occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  bool touching = false;
  for (int i = 1; i <= edge_faces.Extent() && !touching; ++i) {
    touching = edge_faces.FindFromIndex(i).Extent() > 2;
  }
  if (!touching) {
    return body;
  }
  const std::vector<SurfaceGroup> groups = same_surface_groups(*body, kept);
  if (groups.empty()) {
    return body;
  }
  try {
    OCC_CATCH_SIGNALS
    const ShapePtr own = working_copy(*body);
    own_pcurves(own->occt());
    // (mitcad#5052) Before the joined faces give their edges curves on
    // them in place (face_with_touching_lines), also edges of the faces
    // left as they were (FaceCurves).
    const FaceCurves curves_before(own->occt());
    AncestorMap own_edge_faces;
    TopExp::MapShapesAndUniqueAncestors(own->occt(), TopAbs_EDGE, TopAbs_FACE, own_edge_faces);
    const occ::handle<BRepTools_ReShape> reshape = new BRepTools_ReShape();
    const occ::handle<BRepTools_History> history = new BRepTools_History();
    std::vector<std::pair<TopoDS_Face, gp_Dir>> made;
    for (const SurfaceGroup& group : groups) {
      const std::optional<TopoDS_Face> merged = face_with_touching_lines(*own, group, own_edge_faces);
      if (!merged) {
        continue;
      }
      bool first = true;
      for (const int f : group.faces) {
        const TopoDS_Face& face = own->face(f);
        if (first) {
          reshape->Replace(face, *merged);
        } else {
          reshape->Remove(face);
        }
        first = false;
        history->AddModified(face, *merged);
      }
      made.emplace_back(*merged, outward_normal(own->face(group.faces.front())));
    }
    if (made.empty()) {
      return body;
    }
    const TopoDS_Shape result = reshape->Apply(own->occt());
    // (Each joined face in the result once, facing the way its pieces did.)
    for (const auto& [face, normal] : made) {
      int found = 0;
      for (TopExp_Explorer x(result, TopAbs_FACE); x.More(); x.Next()) {
        if (x.Current().IsSame(face)) {
          ++found;
          if (outward_normal(TopoDS::Face(x.Current())).Dot(normal) < 0.0) {
            return body;
          }
        }
      }
      if (found != 1) {
        return body;
      }
    }
    ShapeMap unchanged;
    curves_before.add_kept(unchanged);
    if (!is_valid_where_changed(result, unchanged)) {
      return body;
    }
    FaceNamer namer(result);
    namer.carry(*history, *own);
    namer.set_unified(body->unified());
    const ShapePtr joined = namer.shape();
    joined->copy_notes(*body);
    return joined;
  } catch (const Standard_Failure&) {
    return body;
  }
}

// (mitcad#5644) Whether the faces `group` of `body`, on one cylinder, are
// stacked along whole circles: each edge two of them share lies at one
// height along the cylinder's axis (an arc of a circle round it), within
// the edge's tolerance. Pieces closed round the cylinder that meet along a
// helix's edges or along lines of the cylinder (a modelled thread's or a
// helical sweep's cut, pieces of one face split along a line of it) are no
// such stack, and joined_on_surfaces leaves them as the merge left them.
bool stacked_along_circles(const Shape& body, const std::vector<int>& group) {
  const gp_Ax1 axis = BRepAdaptor_Surface(body.face(group.front()), false).Cylinder().Axis();
  const gp_Vec along(axis.Direction());
  NCollection_DataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher> uses;
  for (const int f : group) {
    const TopoDS_Face& face = body.face(f);
    ShapeMap edges;
    TopExp::MapShapes(face, TopAbs_EDGE, edges);
    for (int i = 1; i <= edges.Extent(); ++i) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges.FindKey(i));
      if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, face)) {
        continue;
      }
      if (int* n = uses.ChangeSeek(edge)) {
        ++*n;
      } else {
        uses.Bind(edge, 1);
      }
    }
  }
  for (NCollection_DataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher>::Iterator it(uses); it.More(); it.Next()) {
    if (it.Value() < 2) {
      continue;
    }
    const TopoDS_Edge& edge = TopoDS::Edge(it.Key());
    const BRepAdaptor_Curve curve(edge);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    const double reach = 2.0 * std::max(BRep_Tool::Tolerance(edge), kOneSurface);
    const double height = gp_Vec(axis.Location(), curve.Value(first)).Dot(along);
    constexpr int kSteps = 16;
    for (int i = 1; i <= kSteps; ++i) {
      const double t = first + (last - first) * static_cast<double>(i) / static_cast<double>(kSteps);
      if (std::abs(gp_Vec(axis.Location(), curve.Value(t)).Dot(along) - height) > reach) {
        return false;
      }
    }
  }
  return true;
}

// (mitcad#6194) Whether the faces `group` of `body`, on one cylinder, are
// the sectors of one ring round it: every edge of theirs is a line of the
// cylinder or an arc of one of the same two circles round its axis, and
// their turns make one whole turn. (A disc's side joined to a body beside
// it, split along the line where the body's face ends and along the
// cylinder's own seam, where the file has one face. The cut of a helix has
// other edges and is no such ring.)
bool ring_of_sectors(const Shape& body, const std::vector<int>& group) {
  const gp_Ax1 axis = BRepAdaptor_Surface(body.face(group.front()), false).Cylinder().Axis();
  const gp_Vec along(axis.Direction());
  double turns = 0.0;
  std::vector<double> heights;
  for (const int f : group) {
    const TopoDS_Face& face = body.face(f);
    const double turn = turn_of(face).first;
    if (turn > kTurn - 1.0e-4) {
      return false;
    }
    turns += turn;
    for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
      if (BRep_Tool::Degenerated(edge)) {
        return false;
      }
      const BRepAdaptor_Curve curve(edge);
      if (curve.GetType() == GeomAbs_Line) {
        if (!curve.Line().Direction().IsParallel(axis.Direction(), kOneSurfaceAngle)) {
          return false;
        }
        continue;
      }
      if (curve.GetType() != GeomAbs_Circle ||
          !curve.Circle().Axis().Direction().IsParallel(axis.Direction(), kOneSurfaceAngle)) {
        return false;
      }
      const double reach = 2.0 * std::max(BRep_Tool::Tolerance(edge), kOneSurface);
      const double height = gp_Vec(axis.Location(), curve.Circle().Location()).Dot(along);
      if (std::none_of(heights.begin(), heights.end(),
                       [height, reach](double h) { return std::abs(h - height) <= reach; })) {
        heights.push_back(height);
      }
    }
  }
  return heights.size() == 2 && std::abs(turns - kTurn) < 1.0e-4;
}

ShapePtr joined_on_surfaces(const ShapePtr& body, const ShapeMap* kept, JoinNearCounts* counts) {
  if (!body || body->face_count() < 2) {
    return body;
  }
  int found = 0;
  const std::vector<SurfaceGroup> groups = same_surface_groups(*body, kept, &found);
  if (counts != nullptr) {
    counts->groups = found;
    counts->near_groups = static_cast<int>(groups.size());
  }
  if (groups.empty()) {
    return body;
  }
  std::vector<std::size_t> all(groups.size());
  for (std::size_t g = 0; g < groups.size(); ++g) {
    all[g] = g;
  }
  // (A group the merge itself does not join, or that it would join into a
  // face winding round its axis, stays apart without a word: nothing is
  // wrong with it.)
  std::vector<std::size_t> winding;
  bool divide_closed = false;
  // (W-1024) Whether the last attempt ended at an allocation that failed: its
  // groups stay apart, the others are joined, and nothing is said of a body
  // that would not be valid.
  bool short_of_memory = false;
  const auto attempt = [&](const std::vector<std::size_t>& chosen, std::vector<std::size_t>& left,
                           bool& bad) -> ShapePtr {
    short_of_memory = false;
    ShapePtr made;
    try {
      if (done_without_failed_allocation(
              [&] {
                fail_occt_allocation_if_asked("face join group");
                made = joined_groups(*body, groups, chosen, left, winding, bad, divide_closed);
              })) {
        return made;
      }
      short_of_memory = true;
    } catch (const Standard_Failure&) {
    }
    bad = true;
    return nullptr;
  };
  std::vector<std::size_t> unjoined;
  bool invalid = false;
  ShapePtr joined = attempt(all, unjoined, invalid);
  // (A group the merge left apart that holds a face closed round its
  // surface: all of them again with the closed faces cut in two first,
  // where that joins more of them.)
  const auto closed_face = [&](std::size_t g) {
    return std::any_of(groups[g].faces.begin(), groups[g].faces.end(), [&](int f) {
      for (TopExp_Explorer x(body->face(f), TopAbs_EDGE); x.More(); x.Next()) {
        if (BRep_Tool::IsClosed(TopoDS::Edge(x.Current()), body->face(f))) {
          return true;
        }
      }
      return false;
    });
  };
  if (!invalid && winding.empty() && std::any_of(unjoined.begin(), unjoined.end(), closed_face)) {
    divide_closed = true;
    std::vector<std::size_t> left;
    bool bad = false;
    const ShapePtr divided = attempt(all, left, bad);
    if (divided && !bad && winding.empty() && left.size() < unjoined.size()) {
      joined = divided;
      unjoined = left;
    } else {
      divide_closed = false;
      winding.clear();
    }
  }
  while (!joined && !invalid && !winding.empty()) {
    for (const std::size_t g : winding) {
      all.erase(std::remove(all.begin(), all.end(), g), all.end());
    }
    if (all.empty()) {
      return body;
    }
    joined = attempt(all, unjoined, invalid);
  }
  std::vector<std::size_t> refused;
  if (!joined && invalid) {
    // Group by group: each joined where the result stays valid with the
    // groups joined before it.
    std::vector<std::size_t> accepted;
    for (const std::size_t g : all) {
      std::vector<std::size_t> trial = accepted;
      trial.push_back(g);
      ShapePtr step = attempt(trial, unjoined, invalid);
      if (step && std::find(unjoined.begin(), unjoined.end(), g) == unjoined.end()) {
        accepted = trial;
        joined = step;
      } else if (invalid && !short_of_memory) {
        refused.push_back(g);
      }
    }
  }
  // (mitcad#5098) Groups of faces closed round one cylinder (each with its
  // seam, a whole turn), stacked along the whole circles between them, that
  // the merge left in pieces or refused: one face made anew from their outer
  // rims (band_joined, as a coil's band, mitcad#4611), on the first piece's
  // surface, the rims' edges and the surface as they were, a seam put in by
  // the healing. An extrusion's side joined to a body imported as a whole,
  // on the same cylinder as the body's face closed round it, each piece's
  // own surface's parameters starting half a turn from the other's: the
  // merge made a face of them that did not check valid (wires of one edge
  // and a seam without its curve on the surface) or left them apart, where
  // the file has one face. A thread's pieces stay as the thread made them.
  {
    ShapePtr current = joined ? joined : body;
    std::vector<std::size_t> rings;
    for (std::size_t g = 0; g < groups.size(); ++g) {
      const std::vector<int>& faces = groups[g].faces;
      const bool closed_bands = faces.size() >= 2 && std::all_of(faces.begin(), faces.end(), [&](int f) {
        const TopoDS_Face& face = body->face(f);
        if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Cylinder) {
          return false;
        }
        const NameList& names = body->face_names(f);
        if (std::any_of(names.begin(), names.end(), thread_piece_name)) {
          return false;
        }
        const auto [turn, seam] = turn_of(face);
        return seam && turn < kTurn + 1.0e-6;
      });
      if (!closed_bands) {
        continue;
      }
      // (mitcad#5644) Stacked along whole circles: each edge two of the
      // pieces share lies at one height along the axis. Or the sectors of
      // one ring (mitcad#6194).
      if (!stacked_along_circles(*body, faces) && !ring_of_sectors(*body, faces)) {
        if (import_trace_on()) {
          std::fprintf(stderr,
                       "geometry: %zu faces closed round one cylinder, left apart by the merge, left apart: they "
                       "meet along edges that are no circles round the axis and are no sectors of one ring: %s\n",
                       faces.size(), group_names(*body, groups[g]).c_str());
        }
        continue;
      }
      rings.push_back(g);
    }
    // (A group's faces on the body as it is now, by their names: each still
    // a face of its own, which a piece the merge joined is not. None where
    // one is not.)
    const auto faces_now = [&](std::size_t g) {
      std::vector<int> now;
      for (const int f : groups[g].faces) {
        const NameList& names = body->face_names(f);
        int index = -1;
        int matches = 0;
        for (int i = 0; i < current->face_count() && !names.empty(); ++i) {
          if (current->face_names(i) == names) {
            index = i;
            ++matches;
          }
        }
        if (matches != 1) {
          return std::vector<int>();
        }
        now.push_back(index);
      }
      return now;
    };
    // (mitcad#6506) All of them at once (bands_joined); those it leaves open
    // again: without the ones it decided, or, where it decided none, each
    // half of them on its own.
    std::vector<std::size_t> banded;
    std::vector<std::vector<std::size_t>> batches;
    if (!rings.empty()) {
      batches.push_back(rings);
    }
    bool first = true;
    while (!batches.empty()) {
      const std::vector<std::size_t> batch = std::move(batches.back());
      batches.pop_back();
      std::vector<BandTry> tries;
      std::vector<std::size_t> of;
      for (const std::size_t g : batch) {
        std::vector<int> now = faces_now(g);
        if (now.empty()) {
          continue;
        }
        BandTry band;
        band.faces = std::move(now);
        tries.push_back(std::move(band));
        of.push_back(g);
      }
      if (first) {
        g_bands_tried += tries.size();
        first = false;
      }
      ShapePtr made;
      try {
        made = bands_joined(*current, tries);
      } catch (const Standard_Failure&) {
        if (tries.size() == 1) {
          tries.front().end = BandTry::End::Left;
          tries.front().why = "the join failed";
        }
      }
      if (made) {
        current = made;
      }
      std::vector<std::size_t> open;
      for (std::size_t k = 0; k < tries.size(); ++k) {
        const BandTry& band = tries[k];
        if (band.end == BandTry::End::Open) {
          open.push_back(of[k]);
          continue;
        }
        const bool one_face = band.end == BandTry::End::Joined;
        if (one_face) {
          banded.push_back(of[k]);
        }
        if (import_trace_on()) {
          std::fprintf(stderr, "geometry: %zu faces closed round one cylinder, left apart by the merge, %s%s: %s\n",
                       band.faces.size(), one_face ? "joined into one face" : "left apart: ",
                       one_face ? "" : band.why.c_str(), group_names(*body, groups[of[k]]).c_str());
        }
      }
      if (open.empty()) {
        continue;
      }
      if (open.size() < tries.size()) {
        batches.push_back(std::move(open));
      } else if (open.size() > 1) {
        const auto half = open.begin() + static_cast<std::ptrdiff_t>(open.size() / 2);
        batches.emplace_back(half, open.end());
        batches.emplace_back(open.begin(), half);
      }
    }
    if (!banded.empty()) {
      const auto joined_now = [&banded](std::size_t g) {
        return std::find(banded.begin(), banded.end(), g) != banded.end();
      };
      unjoined.erase(std::remove_if(unjoined.begin(), unjoined.end(), joined_now), unjoined.end());
      refused.erase(std::remove_if(refused.begin(), refused.end(), joined_now), refused.end());
      joined = current;
    }
  }
  // (Groups the merge left in pieces or refused, under the import's trace,
  // mitcad#4762; with their surface's kind, mitcad#4831.)
  if (import_trace_on()) {
    for (const std::size_t g : unjoined) {
      std::fprintf(stderr, "geometry: faces on one surface left in pieces by the merge (%zu faces on one %s): %s\n",
                   groups[g].faces.size(),
                   kind_name(BRepAdaptor_Surface(body->face(groups[g].faces.front()), false).GetType()),
                   group_names(*body, groups[g]).c_str());
      // (mitcad#4936: each piece's parameters, seam and wires, and the
      // edges between them.)
      if (groups[g].faces.size() <= 4) {
        for (const int f : groups[g].faces) {
          const TopoDS_Face& face = body->face(f);
          double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
          BRepTools::UVBounds(face, u0, u1, v0, v1);
          const auto [turn, seam] = turn_of(face);
          int wires = 0;
          for (TopoDS_Iterator w(face); w.More(); w.Next()) {
            ++wires;
          }
          TopLoc_Location location;
          const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
          std::fprintf(stderr, "geometry:   piece %s: u %.6g..%.6g, v %.6g..%.6g, %s, %d wires, surface %p\n",
                       first_name(*body, f).c_str(), u0, u1, v0, v1, seam ? "closed (a seam)" : "open", wires,
                       static_cast<const void*>(surface.get()));
          (void)turn;
        }
        std::string inside;
        for (const int e : groups[g].inside) {
          const BRepAdaptor_Curve curve(body->edge(e));
          inside += " " + std::to_string(static_cast<int>(curve.GetType())) + (BRep_Tool::Degenerated(body->edge(e)) ? "d" : "");
        }
        std::fprintf(stderr, "geometry:   edges between them (curve kinds):%s\n", inside.c_str());
      }
    }
    for (const std::size_t g : refused) {
      std::fprintf(stderr, "geometry: faces on one surface refused (not valid joined): %s\n",
                   group_names(*body, groups[g]).c_str());
    }
  }
  if (refused.empty()) {
    // (Groups a line where the body touches itself keeps apart, mitcad#4111.)
    return touching_lines_inside(joined ? joined : body, kept);
  }
  if (!joined) {
    joined = std::make_shared<Shape>(*body);
  }
  for (const std::size_t g : refused) {
    const std::string names = group_names(*body, groups[g]);
    if (!names.empty()) {
      joined->add_info("the faces " + names +
                       " lie on one surface but stay apart: joined, the body would not be valid");
    }
  }
  return joined;
}

} // namespace

bool contact_runs_on(const AncestorMap& edge_faces, const TopoDS_Edge& edge, const TopoDS_Face& a,
                     const TopoDS_Face& b, const TopoDS_Vertex& vertex, double tolerance) {
  // The piece's one other edge from the vertex (none where it has none or
  // more than one), and the one face beyond it.
  const auto beyond = [&](const TopoDS_Face& piece, TopoDS_Edge& other) {
    TopoDS_Face face;
    for (TopExp_Explorer x(piece, TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge& e = TopoDS::Edge(x.Current());
      if (e.IsSame(edge) || BRep_Tool::Degenerated(e) || (!other.IsNull() && e.IsSame(other)) ||
          (!TopExp::FirstVertex(e).IsSame(vertex) && !TopExp::LastVertex(e).IsSame(vertex))) {
        continue;
      }
      if (!other.IsNull()) {
        return TopoDS_Face();
      }
      other = e;
    }
    const int index = other.IsNull() ? 0 : edge_faces.FindIndex(other);
    if (index == 0) {
      return face;
    }
    for (const TopoDS_Shape& f : edge_faces(index)) {
      if (f.IsSame(piece)) {
        continue;
      }
      if (!face.IsNull()) {
        return TopoDS_Face();
      }
      face = TopoDS::Face(f);
    }
    return face;
  };
  // Whether the edge lies on the face's surface (elementary), at five
  // points along it.
  const auto on = [tolerance](const TopoDS_Edge& e, const TopoDS_Face& face) {
    const BRepAdaptor_Surface kind(face, false);
    if (!elementary(kind.GetType())) {
      return false;
    }
    TopLoc_Location location;
    occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
    if (surface.IsNull()) {
      return false;
    }
    if (!location.IsIdentity()) {
      surface = occ::down_cast<Geom_Surface>(surface->Transformed(location.Transformation()));
    }
    const double within = tolerance + BRep_Tool::Tolerance(e);
    const BRepAdaptor_Curve curve(e);
    for (int i = 0; i <= 4; ++i) {
      const gp_Pnt point =
          curve.Value(curve.FirstParameter() + i * (curve.LastParameter() - curve.FirstParameter()) / 4.0);
      GeomAPI_ProjectPointOnSurf projection(point, surface);
      if (projection.NbPoints() == 0 || projection.LowerDistance() > within) {
        return false;
      }
    }
    return true;
  };
  TopoDS_Edge ea;
  TopoDS_Edge eb;
  const TopoDS_Face na = beyond(a, ea);
  const TopoDS_Face nb = beyond(b, eb);
  if (na.IsNull() || nb.IsNull() || na.IsSame(b) || nb.IsSame(a)) {
    return false;
  }
  return on(ea, nb) && on(eb, na);
}

} // namespace mitcad::geometry::detail
