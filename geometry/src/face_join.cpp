// SPDX-License-Identifier: MIT
#include "face_join.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <functional>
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
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepLib.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRepTools_ReShape.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ElSLib.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom2dAPI_InterCurveCurve.hxx>
#include <Geom2dConvert.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <IntRes2d_IntersectionPoint.hxx>
#include <IntTools_Context.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_HSequence.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <Precision.hxx>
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
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <gp_Trsf2d.hxx>
#include <gp.hxx>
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
// rational pieces.
template <class Curve, class Point>
occ::handle<Curve> concatenated(std::vector<occ::handle<Curve>> pieces, const std::vector<double>& scales) {
  int degree = 0;
  for (const occ::handle<Curve>& c : pieces) {
    if (c->IsRational()) {
      return nullptr;
    }
    degree = std::max(degree, c->Degree());
  }
  std::vector<Point> poles;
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
    for (int i = from; i <= c->NbPoles(); ++i) {
      poles.push_back(c->Pole(i));
    }
    for (int i = from; i <= c->NbKnots(); ++i) {
      knots.push_back(start + scale * (c->Knot(i) - c->Knot(1)));
      multiplicities.push_back(c->Multiplicity(i));
    }
  }
  NCollection_Array1<Point> pole_array(1, static_cast<int>(poles.size()));
  NCollection_Array1<double> knot_array(1, static_cast<int>(knots.size()));
  NCollection_Array1<int> multiplicity_array(1, static_cast<int>(knots.size()));
  for (std::size_t i = 0; i < poles.size(); ++i) {
    pole_array.SetValue(static_cast<int>(i) + 1, poles[i]);
  }
  for (std::size_t i = 0; i < knots.size(); ++i) {
    knot_array.SetValue(static_cast<int>(i) + 1, knots[i]);
    multiplicity_array.SetValue(static_cast<int>(i) + 1, multiplicities[i]);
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
bool tangent_at(const TopoDS_Edge& a, const TopoDS_Edge& b, const TopoDS_Vertex& v) {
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
  return da.IsParallel(db, 1.0e-6);
}

// The edges of `shape` along one curve between the same two faces, of which
// one is in `faces`, meeting tangentially at vertices of no other edge,
// joined into one edge. The history in `reshape`.
TopoDS_Shape join_edges(const TopoDS_Shape& shape, const ShapeMap& faces, const occ::handle<BRepTools_ReShape>& reshape) {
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
    if (tangent_at(a, b, v)) {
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
      continue;
    }
    const std::vector<double> scales = speed_scales(pieces3d);
    const occ::handle<Geom_BSplineCurve> joined3d = concatenated<Geom_BSplineCurve, gp_Pnt>(pieces3d, scales);
    const occ::handle<Geom2d_BSplineCurve> joineda = concatenated<Geom2d_BSplineCurve, gp_Pnt2d>(pieces_a, scales);
    const occ::handle<Geom2d_BSplineCurve> joinedb = concatenated<Geom2d_BSplineCurve, gp_Pnt2d>(pieces_b, scales);
    if (joined3d.IsNull() || joineda.IsNull() || joinedb.IsNull()) {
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
      continue;
    }
    reshape->Replace(run.front().first.Oriented(run.front().second ? TopAbs_FORWARD : TopAbs_REVERSED), joined);
    for (std::size_t i = 1; i < run.size(); ++i) {
      reshape->Remove(run[i].first);
    }
  }
  return reshape->Apply(shape);
}

} // namespace

// join_surface_pieces on a body of its own (its edges get the joined faces'
// curves in place).
static ShapePtr join_pieces(const Shape& body, const std::vector<int>& faces) {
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
            if (it == left.end()) {
              continue;
            }
            TopLoc_Location ln;
            const occ::handle<Geom_Surface> sn = BRep_Tool::Surface(TopoDS::Face(neighbour), ln);
            if (same_surface(sn, sg) && ln.IsEqual(lg) && neighbour.Orientation() == body.face(root).Orientation()) {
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
  // The groups joined, each into the first piece's place.
  occ::handle<BRepTools_ReShape> faces_reshape = new BRepTools_ReShape();
  std::vector<std::pair<TopoDS_Face, NameList>> joined_faces;
  for (const std::vector<int>& group : groups) {
    std::vector<TopoDS_Face> pieces;
    for (const int i : group) {
      pieces.push_back(TopoDS::Face(body.face(i).Oriented(TopAbs_FORWARD)));
    }
    TopoDS_Face joined = join_faces(pieces);
    if (joined.IsNull()) {
      return nullptr;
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
  // The joined faces' edges along one curve joined.
  ShapeMap joined_set;
  for (const auto& [face, names] : joined_faces) {
    joined_set.Add(face);
  }
  occ::handle<BRepTools_ReShape> edges_reshape = new BRepTools_ReShape();
  const TopoDS_Shape result = join_edges(step->occt(), joined_set, edges_reshape);
  FaceNamer namer(result);
  namer.carry(*edges_reshape->History(), *step);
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
  if (!BRepCheck_Analyzer(changed).IsValid()) {
    return nullptr;
  }
  return namer.shape();
}

// Whether two surfaces are one: the same, copies of one (a cylinder of the
// same frame and radius), or pieces of one B-spline surface (the same along
// u, along v of ranges that meet or overlap, and the same where they do),
// so that a curve on the one is the same curve on the other.
bool same_surface(const occ::handle<Geom_Surface>& a, const occ::handle<Geom_Surface>& b) {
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
  if (sa.IsNull() || sb.IsNull() || sa->UDegree() != sb->UDegree() || sa->VDegree() != sb->VDegree() ||
      sa->NbUPoles() != sb->NbUPoles() || sa->NbUKnots() != sb->NbUKnots() || sa->IsURational() ||
      sa->IsVRational() || sb->IsURational() || sb->IsVRational() || sa->IsUPeriodic() || sa->IsVPeriodic() ||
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
    NCollection_Array2<gp_Pnt> poles(1, nu, 1, na + nb - 1);
    for (int i = 1; i <= nu; ++i) {
      for (int j = 1; j <= na; ++j) {
        poles.SetValue(i, j, joined->Pole(i, j));
      }
      for (int j = 2; j <= nb; ++j) {
        poles.SetValue(i, na + j - 1, next->Pole(i, j));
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
    joined = new Geom_BSplineSurface(poles, uknots, vknots, umults, vmults, joined->UDegree(), degree);
    // (The joint as smooth as the surface it was cut from where it can be.)
    for (int m = 0; m < degree && !joined->RemoveVKnot(ka, m, 1.0e-9); ++m) {
    }
  }
  return joined;
}

ShapePtr join_surface_pieces(const Shape& body, const std::vector<int>& faces) {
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
  std::vector<int> mapped;
  for (const int f : faces) {
    mapped.push_back(own->face_index(copy.of(body.face(f))));
  }
  return join_pieces(*own, mapped);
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
  default:
    break;
  }
  return gp_Pnt2d(u, v);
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

// With `kept` (join_same_surfaces_near) only the groups that hold a face
// not among it; `found`, when given, gets the count of all.
std::vector<SurfaceGroup> same_surface_groups(const Shape& body, const ShapeMap* kept = nullptr,
                                              int* found = nullptr) {
  AncestorMap edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  const auto count = static_cast<std::size_t>(body.face_count());
  std::vector<occ::handle<BRepAdaptor_Surface>> surfaces(count);
  const auto surface_of = [&](int f) -> const BRepAdaptor_Surface& {
    occ::handle<BRepAdaptor_Surface>& s = surfaces[static_cast<std::size_t>(f)];
    if (s.IsNull()) {
      s = new BRepAdaptor_Surface(body.face(f), false);
    }
    return *s;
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
  const auto contact_changes_face = [&](const TopoDS_Edge& edge, int a, int b) {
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
      for (std::size_t p = 0; p < others.size(); ++p) {
        for (std::size_t q = p + 1; q < others.size(); ++q) {
          const BRepAdaptor_Surface& sp = surface_of(others[p]);
          const BRepAdaptor_Surface& sq = surface_of(others[q]);
          if (!elementary(sp.GetType()) || !one_elementary_surface(sp, sq)) {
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
    const bool elementary_pair =
        elementary(surface_of(a).GetType()) && one_elementary_surface(surface_of(a), surface_of(b));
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
    if (!elementary_pair && !spline_pair) {
      continue;
    }
    // (Facing the same way where they meet: not a fin folded back.)
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    const std::optional<gp_Dir> na = elementary_pair ? normal_at(fa, surface_of(a), middle) : normal_on_edge(fa, edge);
    const std::optional<gp_Dir> nb = elementary_pair ? normal_at(fb, surface_of(b), middle) : normal_on_edge(fb, edge);
    if (!na || !nb || na->Dot(*nb) < 0.5) {
      continue;
    }
    if (elementary_pair && pieces_of_one_rounding(a, b) && contact_changes_face(edge, a, b)) {
      continue;
    }
    parent[static_cast<std::size_t>(root(a))] = root(b);
    joints.emplace_back(e, a);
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
  for (auto& entry : by_root) {
    const std::vector<int>& faces = entry.second.faces;
    if (faces.size() < 2 || entry.second.inside.empty()) {
      continue;
    }
    if (found != nullptr) {
      ++*found;
    }
    if (std::any_of(faces.begin(), faces.end(), changed) &&
        std::none_of(faces.begin(), faces.end(), [&body](int f) { return winds_round(body.face(f)); })) {
      groups.push_back(std::move(entry.second));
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
  const auto wrapped = [](double delta, bool periodic) {
    if (periodic) {
      delta -= kTurn * std::round(delta / kTurn);
    }
    return delta;
  };
  const bool u_periodic = to.IsUPeriodic();
  const bool v_periodic = to.IsVPeriodic();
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

// `piece` (a face of a group, on a cylinder, cone, sphere or torus of the
// reference's, one_elementary_surface) on the reference's own surface: its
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
      const double shift = kTurn * std::round(du / kTurn);
      map->b += shift;
      du -= shift;
    }
    if (to.IsVPeriodic()) {
      const double shift = kTurn * std::round(dv / kTurn);
      map->d += shift;
      dv -= shift;
    }
    if (std::abs(du) > 1.0e-5 || std::abs(dv) > 1.0e-5) {
      return TopoDS_Face();
    }
    aligned = true;
  }
  if (!aligned) {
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
        // takes it, the new one for the way this one does).
        if (there->Value(0.5 * (g + h)).Distance(m->Value(0.5 * (f + l))) < 1.0e-5) {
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
TopoDS_Face moved_along_period(const TopoDS_Face& piece, double delta, ShapeMap& done) {
  const TopoDS_Face forward = TopoDS::Face(piece.Oriented(TopAbs_FORWARD));
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(forward, location);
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
  for (std::size_t k = 0; k < order.size(); ++k) {
    const std::size_t i = order[k];
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(now[i], u0, u1, v0, v1);
    const double target = spans[i].first + (k <= after && after + 1 < order.size() ? period : 0.0);
    const double delta = target - u0;
    if (std::abs(delta) < kOneSurfaceAngle) {
      continue;
    }
    const TopoDS_Face moved = moved_along_period(now[i], delta, done);
    if (moved.IsNull()) {
      return;
    }
    reshape->Replace(body.face(group.faces[i]), moved);
  }
}

TopoDS_Shape on_reference_surfaces(const Shape& body, const std::vector<SurfaceGroup>& groups,
                                   const std::vector<std::size_t>& chosen,
                                   const occ::handle<BRepTools_ReShape>& reshape) {
  for (const std::size_t g : chosen) {
    const SurfaceGroup& group = groups[g];
    const TopoDS_Face& reference = body.face(group.faces.front());
    if (BRepAdaptor_Surface(reference, false).GetType() == GeomAbs_Plane) {
      continue;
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
    across_the_seam(body, group, reshape);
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

ShapePtr joined_groups(const Shape& body, const std::vector<SurfaceGroup>& groups,
                       const std::vector<std::size_t>& chosen, std::vector<std::size_t>& unjoined,
                       std::vector<std::size_t>& winding, bool& invalid, bool divide_closed = false) {
  winding.clear();
  unjoined.clear();
  invalid = false;
  const ShapePtr own = working_copy(body);
  own_pcurves(own->occt());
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
  ShapeUpgrade_UnifySameDomain unify(input, true, true, false);
  unify.KeepShapes(keep);
  unify.SetLinearTolerance(kOneSurface);
  unify.SetAngularTolerance(kOneSurfaceAngle);
  unify.SetSafeInputMode(true);
  unify.AllowInternalEdges(false);
  unify.Build();
  const TopoDS_Shape result = unify.Shape();
  if (result.IsNull() || unify.History().IsNull()) {
    invalid = true;
    return nullptr;
  }
  const occ::handle<BRepTools_History> history = reshape->History();
  if (!divided.IsNull()) {
    history->Merge(divided);
  }
  history->Merge(unify.History());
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
  // was found.)
  ShapeMap kept;
  TopExp::MapShapes(own->occt(), TopAbs_FACE, kept);
  if (!is_valid_where_changed(result, kept)) {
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

// Whether a face closed round its surface's axis (a cylinder, cone, sphere
// or torus) has its seam at more than one angle, or holds on both of its
// sides an edge that is no seam line: pieces with their seams at other
// angles joined (OCCT's merge keeps each piece's seam), the rim between the
// seams left between them as an edge.
bool seam_in_pieces(const TopoDS_Face& face) {
  const GeomAbs_SurfaceType type = BRepAdaptor_Surface(face, false).GetType();
  if (type != GeomAbs_Cylinder && type != GeomAbs_Cone && type != GeomAbs_Sphere && type != GeomAbs_Torus) {
    return false;
  }
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  std::optional<double> angle;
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
      const TopoDS_Face fixed = fix.Face();
      // (The rims' edges the healing split, their ranges and parameters
      // as their curves have them.)
      for (TopExp_Explorer y(fixed, TopAbs_EDGE); y.More(); y.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(y.Current());
        if (!BRep_Tool::Degenerated(edge) && (!BRep_Tool::SameRange(edge) || !BRep_Tool::SameParameter(edge))) {
          BRepLib::SameRange(edge);
          builder.SameParameter(edge, false);
          BRepLib::SameParameter(edge, BRep_Tool::Tolerance(edge));
        }
      }
      int count = 0;
      for (TopExp_Explorer x(fixed, TopAbs_FACE); x.More(); x.Next()) {
        ++count;
      }
      if (fixed.IsNull() || count != 1 || seam_in_pieces(fixed)) {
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
  const TopoDS_Shape applied = context->Apply(own->occt());
  ShapeMap kept;
  TopExp::MapShapes(own->occt(), TopAbs_FACE, kept);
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
  if (result.IsNull() || !is_valid_where_changed(result, kept)) {
    return body;
  }
  FaceNamer namer(result);
  namer.carry(*history, *own);
  namer.set_unified(body->unified());
  const ShapePtr seamed = namer.shape();
  seamed->copy_notes(*body);
  if (body->checked_valid().value_or(false)) {
    seamed->set_checked_valid(true);
  }
  return seamed;
}

ShapePtr joined_on_surfaces(const ShapePtr& body, const ShapeMap* kept = nullptr, JoinNearCounts* counts = nullptr);

} // namespace

ShapePtr join_same_surfaces(const ShapePtr& body) {
  if (!body || body->face_count() < 2) {
    return body;
  }
  return with_single_seams(joined_on_surfaces(body));
}

ShapePtr join_same_surfaces_near(const ShapePtr& body, const ShapeMap& kept, JoinNearCounts* counts) {
  if (counts != nullptr) {
    *counts = JoinNearCounts{};
  }
  if (!body || body->face_count() < 2) {
    return body;
  }
  const ShapePtr joined = joined_on_surfaces(body, &kept, counts);
  // (A join works on a copy of the body, none of whose faces are `kept`'s:
  // its seams are then looked at over the whole body, as join_same_surfaces
  // does, the time of the join over it spent already.)
  return with_single_seams(joined, joined == body ? &kept : nullptr, counts != nullptr ? &counts->seams : nullptr);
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
    TopExp::MapShapes(own->occt(), TopAbs_FACE, unchanged);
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
  const auto attempt = [&](const std::vector<std::size_t>& chosen, std::vector<std::size_t>& left,
                           bool& bad) -> ShapePtr {
    try {
      return joined_groups(*body, groups, chosen, left, winding, bad, divide_closed);
    } catch (const Standard_Failure&) {
      bad = true;
      return nullptr;
    }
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
      } else if (invalid) {
        refused.push_back(g);
      }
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

} // namespace mitcad::geometry::detail
