// SPDX-License-Identifier: MIT
// A probe, not a test (mitcad#2594): why the thin wall along an open spline
// drawn through points (as the sketch's Spline tool draws it: a cubic
// through the points by chord length, natural ends, so no curvature at
// either end) fails where an arch by its control points walls. For each
// spline: the thin extrusion through the geometry library on each side,
// then the steps of its open wall one by one as geometry/src/sweep.cpp
// takes them (the open wire's offset by BRepOffsetAPI_MakeOffset with an
// open result, the band between the two sides), with the offset's edges
// (type, length, ends, tolerance, how far from the given distance their
// points lie) and what BRepCheck refuses in the band.
//
// What it showed: on a new plane of the same gp_Pln BRepCheck refused the
// band's offset edges (InvalidCurveOnSurface, their 2D curves projected
// from their 3D offset curves only approximately), for splines through
// points at any thickness and for the arch 1 thick centred. On the plane
// the offset was made on the band passed, but its area came out wrong
// (the 2D curves the offset stores there stray from its exact 3D curves)
// and its prism was refused. Also: the gap between each offset edge's 3D
// curve and its stored 2D curve, the band and its prism with exact 2D
// curves (exact_offset_pcurves in sweep.cpp), and the open offsets of a
// spline and a line joined at a small corner.
//
// test_geometry_loft_shell probe_thin_open_spline

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <sstream>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Wire.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Tool.hxx>
#include <BSplCLib.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <BRepLib.hxx>
#include <BRep_Builder.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_OffsetCurve.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <TopLoc_Location.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <math_Gauss.hxx>
#include <math_Matrix.hxx>
#include <math_Vector.hxx>

#include "mitcad/geometry/extrude.hpp"
#include "../src/sweep.hpp"
#include "bundled_test.hpp"

namespace {

using namespace mitcad::geometry;

// The sketch's cubic through `fit` (core/solver/src/spline.rs,
// interpolate): chord length parameters on [0, 1], the interior ones as
// knots, the ends clamped, no second derivative at either end.
ModelCurve through_points(const std::vector<gp_Pnt>& fit) {
  const int k = static_cast<int>(fit.size()) - 1;
  std::vector<double> params{0.0};
  double total = 0.0;
  for (int i = 1; i <= k; ++i) {
    total += fit[static_cast<std::size_t>(i)].Distance(fit[static_cast<std::size_t>(i - 1)]);
    params.push_back(total);
  }
  for (double& t : params) {
    t /= total;
  }
  const int degree = 3;
  const int n = k + 3;
  std::vector<double> knots(4, 0.0);
  for (int i = 1; i < k; ++i) {
    knots.push_back(params[static_cast<std::size_t>(i)]);
  }
  knots.insert(knots.end(), 4, 1.0);
  NCollection_Array1<double> flat(1, static_cast<int>(knots.size()));
  for (std::size_t i = 0; i < knots.size(); ++i) {
    flat.SetValue(static_cast<int>(i) + 1, knots[i]);
  }
  math_Matrix a(1, n, 1, n, 0.0);
  math_Vector bx(1, n, 0.0);
  math_Vector by(1, n, 0.0);
  int row = 1;
  const auto basis_row = [&](double t, int derivative) {
    math_Matrix basis(1, derivative + 1, 1, degree + 1, 0.0);
    int first = 0;
    BSplCLib::EvalBsplineBasis(derivative, degree + 1, flat, t, first, basis);
    for (int j = 1; j <= degree + 1; ++j) {
      a(row, first + j - 1) = basis(derivative + 1, j);
    }
  };
  a(row, 1) = 1.0;
  bx(row) = fit.front().X();
  by(row) = fit.front().Y();
  ++row;
  a(row, n) = 1.0;
  bx(row) = fit.back().X();
  by(row) = fit.back().Y();
  ++row;
  for (int j = 1; j < k; ++j) {
    basis_row(params[static_cast<std::size_t>(j)], 0);
    bx(row) = fit[static_cast<std::size_t>(j)].X();
    by(row) = fit[static_cast<std::size_t>(j)].Y();
    ++row;
  }
  basis_row(0.0, 2);
  ++row;
  basis_row(1.0, 2);
  const math_Gauss solve(a);
  math_Vector x(1, n);
  math_Vector y(1, n);
  solve.Solve(bx, x);
  solve.Solve(by, y);
  ModelCurve curve;
  curve.kind = ModelCurveKind::BSpline;
  curve.degree = degree;
  curve.knots = knots;
  for (int i = 1; i <= n; ++i) {
    curve.poles.emplace_back(x(i), y(i), 0.0);
  }
  return curve;
}

// The arch by its control points (0, 0), (20, 20), (40, 0), degree 2.
ModelCurve arch() {
  ModelCurve curve;
  curve.kind = ModelCurveKind::BSpline;
  curve.degree = 2;
  curve.poles = {gp_Pnt(0, 0, 0), gp_Pnt(20, 20, 0), gp_Pnt(40, 0, 0)};
  curve.knots = {0, 0, 0, 1, 1, 1};
  return curve;
}

occ::handle<Geom_BSplineCurve> occt_curve(const ModelCurve& c) {
  std::vector<double> distinct;
  std::vector<int> mults;
  for (const double k : c.knots) {
    if (!distinct.empty() && std::abs(k - distinct.back()) <= 1e-12) {
      ++mults.back();
    } else {
      distinct.push_back(k);
      mults.push_back(1);
    }
  }
  NCollection_Array1<gp_Pnt> poles(1, static_cast<int>(c.poles.size()));
  for (std::size_t i = 0; i < c.poles.size(); ++i) {
    poles.SetValue(static_cast<int>(i) + 1, c.poles[i]);
  }
  NCollection_Array1<double> knots(1, static_cast<int>(distinct.size()));
  NCollection_Array1<int> multiplicities(1, static_cast<int>(distinct.size()));
  for (std::size_t i = 0; i < distinct.size(); ++i) {
    knots.SetValue(static_cast<int>(i) + 1, distinct[i]);
    multiplicities.SetValue(static_cast<int>(i) + 1, mults[i]);
  }
  return new Geom_BSplineCurve(poles, knots, multiplicities, c.degree);
}

std::string statuses(const NCollection_List<BRepCheck_Status>& list) {
  std::ostringstream out;
  for (const BRepCheck_Status status : list) {
    if (status != BRepCheck_NoError) {
      BRepCheck::Print(status, out);
    }
  }
  std::string text = out.str();
  std::replace(text.begin(), text.end(), '\n', ' ');
  return text;
}

const char* type_name(GeomAbs_CurveType type) {
  switch (type) {
  case GeomAbs_Line:
    return "line";
  case GeomAbs_Circle:
    return "circle";
  case GeomAbs_BSplineCurve:
    return "bspline";
  case GeomAbs_BezierCurve:
    return "bezier";
  case GeomAbs_OffsetCurve:
    return "offset";
  default:
    return "other";
  }
}

// The largest distance between each edge's 3D curve and its 2D curve on
// the face's surface at the same parameters, printed.
void pcurve_gaps(const TopoDS_Wire& wire, const TopoDS_Face& face, const char* label) {
  int index = 0;
  for (BRepTools_WireExplorer it(wire); it.More(); it.Next()) {
    const TopoDS_Edge& edge = it.Current();
    ++index;
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    double f2 = 0.0;
    double l2 = 0.0;
    const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, f2, l2);
    if (curve.IsNull() || pcurve.IsNull()) {
      std::printf("      %s edge %d: no 3D or 2D curve\n", label, index);
      continue;
    }
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    double worst = 0.0;
    for (int i = 0; i <= 200; ++i) {
      const double u = first + i * (last - first) / 200.0;
      const gp_Pnt2d uv = pcurve->Value(u);
      worst = std::max(worst, curve->Value(u).Distance(surface->Value(uv.X(), uv.Y())));
    }
    std::printf("      %s edge %d: 3D range %.6g..%.6g, 2D range %.6g..%.6g (%s), largest gap %.3g\n", label, index,
                first, last, f2, l2, pcurve->DynamicType()->Name(), worst);
  }
}

void describe_edges(const TopoDS_Wire& wire, const TopoDS_Wire& spine, double distance) {
  int index = 0;
  for (BRepTools_WireExplorer it(wire); it.More(); it.Next()) {
    const TopoDS_Edge& edge = it.Current();
    const BRepAdaptor_Curve curve(edge);
    const double length = GCPnts_AbscissaPoint::Length(curve);
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(curve.LastParameter());
    double worst = 0.0;
    for (int i = 0; i <= 20; ++i) {
      const double u = curve.FirstParameter() + i * (curve.LastParameter() - curve.FirstParameter()) / 20.0;
      BRepExtrema_DistShapeShape closest(BRepBuilderAPI_MakeVertex(curve.Value(u)).Vertex(), spine);
      if (closest.IsDone() && closest.NbSolution() > 0) {
        worst = std::max(worst, std::abs(closest.Value() - distance));
      }
    }
    double first = 0.0;
    double last = 0.0;
    const bool has_3d = !BRep_Tool::Curve(edge, first, last).IsNull();
    std::printf("      edge %d: %s (3D curve %s), %s, length %.6g, (%.6g, %.6g) to (%.6g, %.6g), tolerance %.3g, "
                "off the distance by up to %.3g\n",
                ++index, type_name(curve.GetType()), has_3d ? "yes" : "none",
                edge.Orientation() == TopAbs_REVERSED ? "reversed" : "forward", length, a.X(), a.Y(), b.X(), b.Y(),
                BRep_Tool::Tolerance(edge), worst);
  }
  int edges = 0;
  for (TopExp_Explorer e(wire, TopAbs_EDGE); e.More(); e.Next()) {
    ++edges;
  }
  if (edges != index) {
    std::printf("      the wire explorer walks %d of its %d edges\n", index, edges);
  }
}

// The open wire moved `distance` to its left or right, as offset_open does,
// and its edges described.
TopoDS_Wire offset_side(const gp_Pln& plane, const TopoDS_Face& base, const TopoDS_Wire& wire, double distance,
                        bool left, GeomAbs_JoinType join = GeomAbs_Intersection) {
  const TopoDS_Edge probe = TopoDS::Edge(TopExp_Explorer(wire, TopAbs_EDGE).Current());
  const BRepAdaptor_Curve curve(probe);
  gp_Pnt at;
  gp_Vec tangent;
  curve.D1((curve.FirstParameter() + curve.LastParameter()) / 2.0, at, tangent);
  if (probe.Orientation() == TopAbs_REVERSED) {
    tangent.Reverse();
  }
  const gp_Vec to_left = gp_Vec(plane.Axis().Direction()).Crossed(tangent).Normalized();
  for (const bool reversed : {!left, left}) {
    BRepOffsetAPI_MakeOffset offset;
    offset.Init(base, join, true);
    offset.AddWire(reversed ? TopoDS::Wire(wire.Reversed()) : wire);
    offset.Perform(distance);
    if (!offset.IsDone()) {
      std::printf("    %s %g: the offset fails\n", left ? "left" : "right", distance);
      return TopoDS_Wire();
    }
    std::vector<TopoDS_Wire> wires;
    for (TopExp_Explorer w(offset.Shape(), TopAbs_WIRE); w.More(); w.Next()) {
      wires.push_back(TopoDS::Wire(w.Current()));
    }
    if (wires.size() != 1) {
      std::printf("    %s %g: the offset has %zu wires\n", left ? "left" : "right", distance, wires.size());
      return TopoDS_Wire();
    }
    BRepExtrema_DistShapeShape nearest(BRepBuilderAPI_MakeVertex(at).Vertex(), wires.front());
    const double side = gp_Vec(at, nearest.PointOnShape2(1)).Dot(to_left);
    if ((side > 0.0) != left) {
      continue;
    }
    std::printf("    %s %g (wire %s):\n", left ? "left" : "right", distance, reversed ? "reversed" : "as it is");
    describe_edges(wires.front(), wire, distance);
    pcurve_gaps(wires.front(), base, "stored on the offset's plane:");
    return wires.front();
  }
  std::printf("    %s %g: neither way gives that side\n", left ? "left" : "right", distance);
  return TopoDS_Wire();
}

// The offset wire with each edge's 3D curve built again from its 2D curve
// on `surface` within 1e-7 (the offset's own are approximated with a
// coarser tolerance).
TopoDS_Wire rebuilt_3d(const TopoDS_Wire& wire, const occ::handle<Geom_Surface>& surface) {
  BRepBuilderAPI_MakeWire maker;
  BRep_Builder builder;
  for (BRepTools_WireExplorer it(wire); it.More(); it.Next()) {
    const TopoDS_Edge& edge = it.Current();
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> pcurve =
        BRep_Tool::CurveOnSurface(edge, surface, TopLoc_Location(), first, last);
    if (pcurve.IsNull()) {
      std::printf("      rebuilt 3D: an edge has no 2D curve on the offset's surface\n");
      return TopoDS_Wire();
    }
    BRepBuilderAPI_MakeEdge made(pcurve, surface, first, last);
    if (!made.IsDone()) {
      std::printf("      rebuilt 3D: an edge could not be made again\n");
      return TopoDS_Wire();
    }
    TopoDS_Edge fresh = made.Edge();
    BRepLib::BuildCurves3d(fresh, 1.0e-7, GeomAbs_C1, 14, 0);
    builder.UpdateEdge(fresh, BRep_Tool::Tolerance(fresh));
    maker.Add(fresh);
    if (!maker.IsDone()) {
      std::printf("      rebuilt 3D: the edges do not join (error %d)\n", static_cast<int>(maker.Error()));
      return TopoDS_Wire();
    }
  }
  return maker.Wire();
}

// The single-curve wire moved `distance` to its left or right as one exact
// offset curve (Geom_OffsetCurve about the plane's normal).
TopoDS_Wire exact_offset(const gp_Pln& plane, const TopoDS_Wire& wire, double distance, bool left) {
  const TopoDS_Edge edge = TopoDS::Edge(TopExp_Explorer(wire, TopAbs_EDGE).Current());
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> basis = BRep_Tool::Curve(edge, first, last);
  // The offset of T x N lies to the right of the curve as it runs.
  const double signed_distance = (left == (edge.Orientation() == TopAbs_REVERSED)) ? distance : -distance;
  const occ::handle<Geom_OffsetCurve> curve =
      new Geom_OffsetCurve(new Geom_TrimmedCurve(basis, first, last), signed_distance, plane.Axis().Direction());
  const TopoDS_Edge moved = BRepBuilderAPI_MakeEdge(curve).Edge();
  std::printf("    exact offset curve %s %g:\n", left ? "left" : "right", distance);
  const TopoDS_Wire result = BRepBuilderAPI_MakeWire(moved).Wire();
  describe_edges(result, wire, distance);
  return result;
}

void check_band(const TopoDS_Face& face, const TopoDS_Wire& outline, const char* label);

// The band between the two sides, as open_wall builds it, and what BRepCheck
// says of it.
void band_between(const gp_Pln& plane, const occ::handle<Geom_Surface>& surface, const TopoDS_Wire& spine,
                  const TopoDS_Wire& right, const TopoDS_Wire& left) {
  struct Run {
    std::vector<TopoDS_Edge> edges;
    gp_Pnt first;
    gp_Pnt last;
  };
  const auto run_of = [](const TopoDS_Wire& wire) {
    Run run;
    for (BRepTools_WireExplorer it(wire); it.More(); it.Next()) {
      run.edges.push_back(it.Current());
    }
    TopoDS_Vertex a;
    TopoDS_Vertex b;
    TopExp::Vertices(run.edges.front(), a, b, true);
    run.first = BRep_Tool::Pnt(a);
    TopExp::Vertices(run.edges.back(), a, b, true);
    run.last = BRep_Tool::Pnt(b);
    return run;
  };
  const Run chain = run_of(spine);
  Run one = run_of(right);
  Run two = run_of(left);
  for (Run* run : {&one, &two}) {
    if (run->last.Distance(chain.first) < run->first.Distance(chain.first)) {
      std::reverse(run->edges.begin(), run->edges.end());
      std::swap(run->first, run->last);
    }
  }
  BRepBuilderAPI_MakeWire maker;
  for (const TopoDS_Edge& edge : one.edges) {
    maker.Add(edge);
  }
  std::printf("    tips: %.3g and %.3g long\n", one.last.Distance(two.last), two.first.Distance(one.first));
  maker.Add(BRepBuilderAPI_MakeEdge(one.last, two.last).Edge());
  for (auto it = two.edges.rbegin(); it != two.edges.rend(); ++it) {
    maker.Add(*it);
  }
  maker.Add(BRepBuilderAPI_MakeEdge(two.first, one.first).Edge());
  if (!maker.IsDone()) {
    std::printf("    the band's outline does not close (error %d)\n", static_cast<int>(maker.Error()));
    return;
  }
  TopoDS_Wire outline = maker.Wire();
  {
    BRepBuilderAPI_MakeFace probe(plane, outline, false);
    const bool clockwise =
        BRepTopAdaptor_FClass2d(probe.Face(), Precision::Confusion()).PerformInfinitePoint() == TopAbs_IN;
    if (clockwise) {
      outline = TopoDS::Wire(outline.Reversed());
    }
  }
  BRepBuilderAPI_MakeFace face_maker(plane, outline, true);
  if (!face_maker.IsDone()) {
    std::printf("    no band face\n");
    return;
  }
  check_band(face_maker.Face(), outline, "on the plane");
  // The same outline on the surface the offset was made on, whose 2D
  // curves the offset's edges carry.
  BRepBuilderAPI_MakeFace on_surface(surface, outline, true);
  if (on_surface.IsDone()) {
    check_band(on_surface.Face(), outline, "on the offset's own surface");
    // The fix: the offset edges' 2D curves made exact from their 3D
    // curves, and the band extruded 10 as the thin extrusion does.
    const TopoDS_Face exact = on_surface.Face();
    const int set = mitcad::geometry::detail::exact_offset_pcurves(exact);
    std::printf("    %d edges given exact 2D curves\n", set);
    pcurve_gaps(BRepTools::OuterWire(exact), exact, "after:");
    check_band(exact, outline, "with exact 2D curves");
    BRepPrimAPI_MakePrism prism(exact, gp_Vec(0, 0, 10));
    if (!prism.IsDone()) {
      std::printf("    no prism\n");
      return;
    }
    GProp_GProps volume;
    BRepGProp::VolumeProperties(prism.Shape(), volume);
    const BRepCheck_Analyzer solid(prism.Shape());
    std::printf("    prism: volume %.9f, valid %d\n", std::abs(volume.Mass()), solid.IsValid() ? 1 : 0);
    if (!solid.IsValid()) {
      NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> subs;
      TopExp::MapShapes(prism.Shape(), subs);
      for (int i = 1; i <= subs.Extent(); ++i) {
        const occ::handle<BRepCheck_Result>& result = solid.Result(subs(i));
        if (result.IsNull()) {
          continue;
        }
        for (result->InitContextIterator(); result->MoreShapeInContext(); result->NextShapeInContext()) {
          const std::string text = statuses(result->StatusOnShape());
          if (!text.empty()) {
            std::printf("      prism sub-shape %d (type %d) in shape of type %d: %s\n", i,
                        static_cast<int>(subs(i).ShapeType()),
                        static_cast<int>(result->ContextualShape().ShapeType()), text.c_str());
          }
        }
      }
    }
  } else {
    std::printf("    no band face on the offset's own surface\n");
  }
}

void check_band(const TopoDS_Face& face, const TopoDS_Wire& outline, const char* label) {
  GProp_GProps area;
  BRepGProp::SurfaceProperties(face, area);
  const BRepCheck_Analyzer analyzer(face);
  std::printf("    band %s: area %.6g, valid %d\n", label, area.Mass(), analyzer.IsValid() ? 1 : 0);
  if (analyzer.IsValid()) {
    return;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> subs;
  TopExp::MapShapes(face, subs);
  for (int i = 1; i <= subs.Extent(); ++i) {
    const occ::handle<BRepCheck_Result>& result = analyzer.Result(subs(i));
    if (result.IsNull()) {
      continue;
    }
    for (result->InitContextIterator(); result->MoreShapeInContext(); result->NextShapeInContext()) {
      const std::string text = statuses(result->StatusOnShape());
      if (!text.empty()) {
        std::printf("      sub-shape %d (type %d) in shape of type %d: %s\n", i, static_cast<int>(subs(i).ShapeType()),
                    static_cast<int>(result->ContextualShape().ShapeType()), text.c_str());
      }
    }
  }
  occ::handle<BRepCheck_Wire> wire_check = new BRepCheck_Wire(outline);
  TopoDS_Edge e1;
  TopoDS_Edge e2;
  if (wire_check->SelfIntersect(face, e1, e2, false) == BRepCheck_SelfIntersectingWire) {
    int i1 = 0;
    int i2 = 0;
    int index = 0;
    for (BRepTools_WireExplorer it(outline, face); it.More(); it.Next()) {
      ++index;
      if (it.Current().IsSame(e1)) i1 = index;
      if (it.Current().IsSame(e2)) i2 = index;
    }
    const BRepAdaptor_Curve c1(e1);
    const BRepAdaptor_Curve c2(e2);
    std::printf("      self-intersection between edges %d and %d of the outline (%s, %s); their distance %.3g\n", i1, i2,
                type_name(c1.GetType()), type_name(c2.GetType()),
                BRepExtrema_DistShapeShape(e1, e2).Value());
  }
}

void walls(const char* label, const ModelCurve& curve) {
  std::printf("== %s\n", label);
  const gp_Pln plane(gp::XOY());
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(occt_curve(curve)).Edge();
  const TopoDS_Wire spine = BRepBuilderAPI_MakeWire(edge).Wire();
  for (const auto& [location, name] :
       std::vector<std::pair<WallLocation, const char*>>{{WallLocation::Side1, "side 1"},
                                                         {WallLocation::Side2, "side 2"},
                                                         {WallLocation::Center, "center"}}) {
    for (const double thickness : {1.0, 2.0}) {
      ExtrudeFeatureSpec spec;
      spec.feature = "F2";
      spec.side1.distance = 10.0;
      spec.side1.thin = ThinWall{location, thickness, 0.0};
      spec.chains = {{PathCurve{"c1", curve}}};
      spec.chain_keys = {"r{c1}"};
      try {
        const ShapePtr wall = extrude_feature(spec);
        GProp_GProps props;
        BRepGProp::VolumeProperties(wall->occt(), props);
        std::printf("  %s %g: ok, volume %.6f\n", name, thickness, props.Mass());
      } catch (const std::exception& e) {
        std::printf("  %s %g: %s\n", name, thickness, e.what());
      }
    }
  }
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(plane).Face();
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(base);
  for (const double thickness : {1.0, 2.0}) {
    std::printf("  steps of side 1, %g:\n", thickness);
    try {
      OCC_CATCH_SIGNALS
      const TopoDS_Wire right = offset_side(plane, base, spine, thickness, false);
      if (!right.IsNull()) {
        band_between(plane, surface, spine, right, spine);
      }
      std::printf("  steps of side 2, %g:\n", thickness);
      const TopoDS_Wire left = offset_side(plane, base, spine, thickness, true);
      if (!left.IsNull()) {
        band_between(plane, surface, spine, spine, left);
      }
      std::printf("  steps of center, %g:\n", thickness);
      const TopoDS_Wire r = offset_side(plane, base, spine, thickness / 2.0, false);
      const TopoDS_Wire l = offset_side(plane, base, spine, thickness / 2.0, true);
      if (!r.IsNull() && !l.IsNull()) {
        band_between(plane, surface, spine, r, l);
      }
      // The remedies tried: the offset's 3D curves built again tightly from
      // its 2D curves, the arc join, and one exact offset curve per side.
      std::printf("  remedy, side 1 %g with its 3D curves rebuilt:\n", thickness);
      if (!right.IsNull()) {
        const TopoDS_Wire tight = rebuilt_3d(right, surface);
        if (!tight.IsNull()) {
          band_between(plane, surface, spine, tight, spine);
        }
      }
      std::printf("  remedy, center %g with its 3D curves rebuilt:\n", thickness);
      if (!r.IsNull() && !l.IsNull()) {
        const TopoDS_Wire tight_r = rebuilt_3d(r, surface);
        const TopoDS_Wire tight_l = rebuilt_3d(l, surface);
        if (!tight_r.IsNull() && !tight_l.IsNull()) {
          band_between(plane, surface, spine, tight_r, tight_l);
        }
      }
      std::printf("  remedy, side 1 %g with the arc join:\n", thickness);
      const TopoDS_Wire arc_right = offset_side(plane, base, spine, thickness, false, GeomAbs_Arc);
      if (!arc_right.IsNull()) {
        band_between(plane, surface, spine, arc_right, spine);
      }
      std::printf("  remedy, exact offset curves, side 1, side 2 and center %g:\n", thickness);
      band_between(plane, surface, spine, exact_offset(plane, spine, thickness, false), spine);
      band_between(plane, surface, spine, spine, exact_offset(plane, spine, thickness, true));
      band_between(plane, surface, spine, exact_offset(plane, spine, thickness / 2.0, false),
                   exact_offset(plane, spine, thickness / 2.0, true));
    } catch (const Standard_Failure& e) {
      std::printf("    OCCT failure: %s\n", e.what());
    } catch (const std::exception& e) {
      std::printf("    failure: %s\n", e.what());
    }
  }
}

// The five-point spline and a line on from its end to (80, 40): the
// chain's walls, and what OCCT's open offset gives on each side with each
// join (how many wires, their edges).
void chain(const ModelCurve& spline) {
  std::printf("== the five-point spline and a line on from its end to (80, 40)\n");
  ModelCurve line;
  line.kind = ModelCurveKind::Line;
  line.start = gp_Pnt(60, 50, 0);
  line.end = gp_Pnt(80, 40, 0);
  for (const auto& [location, name] :
       std::vector<std::pair<WallLocation, const char*>>{{WallLocation::Side1, "side 1"},
                                                         {WallLocation::Side2, "side 2"},
                                                         {WallLocation::Center, "center"}}) {
    for (const double thickness : {1.0, 2.0}) {
      ExtrudeFeatureSpec spec;
      spec.feature = "F2";
      spec.side1.distance = 10.0;
      spec.side1.thin = ThinWall{location, thickness, 0.0};
      spec.chains = {{PathCurve{"c1", spline}, PathCurve{"c7", line}}};
      spec.chain_keys = {"r{c1,c7}"};
      try {
        const ShapePtr wall = extrude_feature(spec);
        GProp_GProps props;
        BRepGProp::VolumeProperties(wall->occt(), props);
        std::printf("  %s %g: ok, volume %.6f, valid %d\n", name, thickness, props.Mass(),
                    BRepCheck_Analyzer(wall->occt()).IsValid() ? 1 : 0);
      } catch (const std::exception& e) {
        std::printf("  %s %g: %s\n", name, thickness, e.what());
      }
    }
  }
  const gp_Pln plane(gp::XOY());
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(plane).Face();
  BRepBuilderAPI_MakeWire maker;
  maker.Add(BRepBuilderAPI_MakeEdge(occt_curve(spline)).Edge());
  maker.Add(BRepBuilderAPI_MakeEdge(line.start, line.end).Edge());
  const TopoDS_Wire wire = maker.Wire();
  for (const GeomAbs_JoinType join : {GeomAbs_Intersection, GeomAbs_Arc}) {
    for (const bool reversed : {false, true}) {
      for (const double distance : {0.5, 1.0, 2.0}) {
        std::printf("  offset %g, %s join, wire %s (to its %s):\n", distance,
                    join == GeomAbs_Arc ? "arc" : "intersection", reversed ? "reversed" : "as it is",
                    reversed ? "right" : "left");
        try {
          OCC_CATCH_SIGNALS
          BRepOffsetAPI_MakeOffset offset;
          offset.Init(base, join, true);
          offset.AddWire(reversed ? TopoDS::Wire(wire.Reversed()) : wire);
          offset.Perform(distance);
          if (!offset.IsDone()) {
            std::printf("    not done\n");
            continue;
          }
          int wires = 0;
          for (TopExp_Explorer w(offset.Shape(), TopAbs_WIRE); w.More(); w.Next()) {
            std::printf("    wire %d:\n", ++wires);
            describe_edges(TopoDS::Wire(w.Current()), wire, distance);
          }
          if (wires == 0) {
            std::printf("    no wire\n");
          }
        } catch (const Standard_Failure& e) {
          std::printf("    OCCT failure: %s\n", e.what());
        }
      }
    }
  }
}

} // namespace

MITCAD_BUNDLED_TEST(probe_thin_open_spline) {
  walls("arch by control points (0, 0), (20, 20), (40, 0)", arch());
  const ModelCurve three = through_points({gp_Pnt(0, 0, 0), gp_Pnt(20, 10, 0), gp_Pnt(40, 0, 0)});
  walls("spline through (0, 0), (20, 10), (40, 0)", three);
  const ModelCurve five = through_points(
      {gp_Pnt(0, 50, 0), gp_Pnt(15, 58, 0), gp_Pnt(30, 60, 0), gp_Pnt(45, 58, 0), gp_Pnt(60, 50, 0)});
  walls("spline through five points (0, 50) to (60, 50)", five);
  chain(five);
  return 0;
}
