// SPDX-License-Identifier: MIT
#include "canonical.hpp"

#include <algorithm>
#include <cmath>
#include <memory>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepTools.hxx>
#include <BRepTools_Modification.hxx>
#include <BRepTools_Modifier.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <ElCLib.hxx>
#include <ElSLib.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomConvert_ConvType.hxx>
#include <GeomConvert_CurveToAnaCurve.hxx>
#include <GeomConvert_SurfToAnaSurf.hxx>
#include <GeomProjLib.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_Circle.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Ellipse.hxx>
#include <Geom_ElementarySurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

namespace mitcad::geometry::detail {
namespace {

template <class T>
using ShapeData = NCollection_DataMap<TopoDS_Shape, T, TopTools_ShapeMapHasher>;

// A surface or curve is exactly analytic within this (OCCT's confusion
// tolerance): the roundings OCCT walks as B-splines lie within 1e-13 of
// their cylinders, their arcs within 1e-8 of their circles.
constexpr double kExact = 1e-7;

constexpr double kPi = 3.14159265358979323846;

bool spline_surface(const occ::handle<Geom_Surface>& surface) {
  return surface->IsKind(STANDARD_TYPE(Geom_BSplineSurface)) || surface->IsKind(STANDARD_TYPE(Geom_BezierSurface));
}

bool spline_curve(occ::handle<Geom_Curve> curve) {
  while (curve->IsKind(STANDARD_TYPE(Geom_TrimmedCurve))) {
    curve = occ::down_cast<Geom_TrimmedCurve>(curve)->BasisCurve();
  }
  return curve->IsKind(STANDARD_TYPE(Geom_BSplineCurve)) || curve->IsKind(STANDARD_TYPE(Geom_BezierCurve));
}

// The pcurve of `curve` (from `first` to `last`, in global coordinates) on
// `surface` when that is a cylinder, as a straight line in (u, v)
// parameterized as the curve is, through where the curve's ends lie on it:
// a helix about the cylinder's axis whose turn and rise go in proportion to
// its parameter (a coil's corner, exactly a line on the unrolled cylinder),
// or a line along the axis. Null when the surface is not a cylinder or the
// curve lies farther than `within` from the line's points on the cylinder
// at the same parameters; `deviation` is how far it lies at most (densely
// sampled, with a tenth to spare: the edge's tolerance).
occ::handle<Geom2d_Curve> line_on(const occ::handle<Geom_Curve>& curve, double first, double last,
                                  const occ::handle<Geom_Surface>& surface, double within, double& deviation) {
  const occ::handle<Geom_CylindricalSurface> cylinder = occ::down_cast<Geom_CylindricalSurface>(surface);
  if (cylinder.IsNull() || !(first < last)) {
    return occ::handle<Geom2d_Curve>();
  }
  const gp_Cylinder shape = cylinder->Cylinder();
  // The curve's u unwrapped from sample to sample (each a small part of a
  // turn from the one before).
  constexpr int kSamples = 32;
  gp_Pnt2d start;
  gp_Pnt2d end;
  double before = 0.0;
  for (int k = 0; k <= kSamples; ++k) {
    double u = 0.0;
    double v = 0.0;
    ElSLib::Parameters(shape, curve->Value(first + (last - first) * k / kSamples), u, v);
    if (k > 0) {
      u += std::round((before - u) / (2.0 * kPi)) * (2.0 * kPi);
    } else {
      start = gp_Pnt2d(u, v);
    }
    before = u;
    end = gp_Pnt2d(u, v);
  }
  NCollection_Array1<gp_Pnt2d> poles(1, 2);
  poles.SetValue(1, start);
  poles.SetValue(2, end);
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, first);
  knots.SetValue(2, last);
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities.SetValue(1, 2);
  multiplicities.SetValue(2, 2);
  const occ::handle<Geom2d_BSplineCurve> line = new Geom2d_BSplineCurve(poles, knots, multiplicities, 1);
  constexpr int kChecks = 8 * kSamples;
  double farthest = 0.0;
  for (int k = 0; k <= kChecks; ++k) {
    const double t = first + (last - first) * k / kChecks;
    const gp_Pnt2d uv = line->Value(t);
    farthest = std::max(farthest, cylinder->Value(uv.X(), uv.Y()).Distance(curve->Value(t)));
  }
  if (farthest > within) {
    return occ::handle<Geom2d_Curve>();
  }
  deviation = 1.1 * farthest;
  return occ::handle<Geom2d_Curve>(line);
}

// The faces' and edges' new geometry; every pcurve on a changed face, and
// of a changed edge, is the projection of the edge's 3D curve, moved into
// the period of the old pcurve (or of the face's middle); with `lines` a
// pcurve on a changed face that is a cylinder is a line where it can be
// (line_on, within `lines`).
class Canonical : public BRepTools_Modification {
public:
  struct Face {
    occ::handle<Geom_Surface> surface; // in the face's local frame, normal the old one's way
    gp_Pnt2d middle; // the face's middle on the new surface
  };
  struct Edge {
    occ::handle<Geom_Curve> curve; // in global coordinates
    double first = 0.0;
    double last = 0.0;
  };
  ShapeData<Face> faces;
  ShapeData<Edge> edges;
  double lines = 0.0;

  bool NewSurface(const TopoDS_Face& F, occ::handle<Geom_Surface>& S, TopLoc_Location& L, double& Tol,
                  bool& RevWires, bool& RevFace) override {
    const Face* face = faces.Seek(F);
    if (face == nullptr) {
      return false;
    }
    BRep_Tool::Surface(F, L);
    S = face->surface;
    Tol = std::max(BRep_Tool::Tolerance(F), kExact);
    RevWires = false;
    RevFace = false;
    return true;
  }

  bool NewCurve(const TopoDS_Edge& E, occ::handle<Geom_Curve>& C, TopLoc_Location& L, double& Tol) override {
    const Edge* edge = edges.Seek(E);
    if (edge == nullptr) {
      return false;
    }
    C = edge->curve;
    L = TopLoc_Location();
    Tol = std::max(BRep_Tool::Tolerance(E), kExact);
    return true;
  }

  bool NewPoint(const TopoDS_Vertex&, gp_Pnt&, double&) override { return false; }

  bool NewCurve2d(const TopoDS_Edge& E, const TopoDS_Face& F, const TopoDS_Edge&, const TopoDS_Face&,
                  occ::handle<Geom2d_Curve>& C, double& Tol) override {
    const Face* face = faces.Seek(F);
    const Edge* edge = edges.Seek(E);
    if (face == nullptr && edge == nullptr) {
      return false;
    }
    occ::handle<Geom_Curve> curve;
    double first = 0.0;
    double last = 0.0;
    if (edge != nullptr) {
      curve = edge->curve;
      first = edge->first;
      last = edge->last;
    } else {
      TopLoc_Location location;
      curve = BRep_Tool::Curve(E, location, first, last);
      if (curve.IsNull()) {
        return false;
      }
      curve = occ::down_cast<Geom_Curve>(curve->Transformed(location.Transformation()));
    }
    TopLoc_Location location;
    occ::handle<Geom_Surface> surface = BRep_Tool::Surface(F, location);
    if (face != nullptr) {
      surface = face->surface;
    }
    surface = occ::down_cast<Geom_Surface>(surface->Transformed(location.Transformation()));
    double tolerance = kExact;
    C.Nullify();
    if (face != nullptr && lines > 0.0) {
      C = line_on(curve, first, last, surface, lines, tolerance);
    }
    if (C.IsNull()) {
      tolerance = kExact;
      C = GeomProjLib::Curve2d(curve, first, last, surface, tolerance);
    }
    if (C.IsNull()) {
      return false;
    }
    // Into the period where the face's other pcurves lie.
    gp_Pnt2d reference;
    if (face != nullptr) {
      reference = face->middle;
    } else {
      double f = 0.0;
      double l = 0.0;
      const occ::handle<Geom2d_Curve> old = BRep_Tool::CurveOnSurface(E, F, f, l);
      if (old.IsNull()) {
        return false;
      }
      reference = old->Value((f + l) / 2);
    }
    const gp_Pnt2d middle = C->Value((first + last) / 2);
    gp_Vec2d shift(0.0, 0.0);
    if (surface->IsUPeriodic()) {
      shift.SetX(-std::round((middle.X() - reference.X()) / surface->UPeriod()) * surface->UPeriod());
    }
    if (surface->IsVPeriodic()) {
      shift.SetY(-std::round((middle.Y() - reference.Y()) / surface->VPeriod()) * surface->VPeriod());
    }
    if (shift.Magnitude() > 0.0) {
      C->Translate(shift);
    }
    Tol = std::max({BRep_Tool::Tolerance(E), tolerance, kExact});
    return true;
  }

  bool NewParameter(const TopoDS_Vertex& V, const TopoDS_Edge& E, double& P, double& Tol) override {
    const Edge* edge = edges.Seek(E);
    if (edge == nullptr) {
      return false;
    }
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(E, first, last);
    P = V.IsSame(first) ? edge->first : edge->last;
    Tol = std::max(BRep_Tool::Tolerance(V), kExact);
    return true;
  }

  GeomAbs_Shape Continuity(const TopoDS_Edge& E, const TopoDS_Face& F1, const TopoDS_Face& F2, const TopoDS_Edge&,
                           const TopoDS_Face&, const TopoDS_Face&) override {
    return BRep_Tool::Continuity(E, F1, F2);
  }
};

// `analytic` (in the face's local frame) as the new surface of `face`,
// whose own surface is `surface`: its normal turned the old one's way, and
// with `seam_away` a surface closed round its axis (a cylinder, cone,
// sphere or torus) turned about that axis so that its seam lies opposite
// the face's middle (mitcad#1849). None when the face's middle lies farther
// than ten times `exact` from it.
std::optional<Canonical::Face> placed(const TopoDS_Face& face, const occ::handle<Geom_Surface>& surface,
                                      occ::handle<Geom_Surface> analytic, double exact, bool seam_away) {
  // Which way the new surface's normal points, at the face's middle.
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  gp_Pnt point;
  gp_Vec du;
  gp_Vec dv;
  surface->D1((u0 + u1) / 2, (v0 + v1) / 2, point, du, dv);
  const gp_Vec normal = du.Crossed(dv);
  GeomAPI_ProjectPointOnSurf projection(point, analytic);
  if (projection.NbPoints() == 0 || projection.LowerDistance() > exact * 10) {
    return std::nullopt;
  }
  double u = 0.0;
  double v = 0.0;
  projection.LowerDistanceParameters(u, v);
  gp_Pnt on;
  analytic->D1(u, v, on, du, dv);
  const gp_Vec analytic_normal = du.Crossed(dv);
  if (normal.Magnitude() < 1e-12 || analytic_normal.Magnitude() < 1e-12) {
    return std::nullopt;
  }
  // The new surface's normal the old one's way (the face keeps its
  // orientation in the shell).
  if (normal.Dot(analytic_normal) < 0.0) {
    analytic->UReverse();
    GeomAPI_ProjectPointOnSurf again(point, analytic);
    if (again.NbPoints() == 0) {
      return std::nullopt;
    }
    again.LowerDistanceParameters(u, v);
  }
  // The seam opposite the face's middle (u = pi there), so that it runs
  // through no face or region built on the surface near the face: the
  // regions past a narrow face are bounded by the surface with its own seam
  // (cutouts.cpp side_of), mitcad#1849. Turned the way that brings the
  // middle there (a left-handed frame counts the other way).
  if (seam_away && analytic->IsUPeriodic()) {
    const occ::handle<Geom_ElementarySurface> revolved = occ::down_cast<Geom_ElementarySurface>(analytic);
    const double period = analytic->UPeriod();
    const auto off_pi = [&](double at) {
      const double d = std::remainder(at - kPi, period);
      return std::abs(d);
    };
    if (!revolved.IsNull() && off_pi(u) > 1e-9) {
      const gp_Ax1 axis = revolved->Axis();
      double turn = u - kPi;
      for (int attempt = 0; attempt < 2; ++attempt) {
        const occ::handle<Geom_Surface> turned = occ::down_cast<Geom_Surface>(analytic->Rotated(axis, turn));
        if (turned.IsNull()) {
          break;
        }
        GeomAPI_ProjectPointOnSurf projected(point, turned);
        if (projected.NbPoints() == 0 || projected.LowerDistance() > exact * 10) {
          break;
        }
        double tu = 0.0;
        double tv = 0.0;
        projected.LowerDistanceParameters(tu, tv);
        if (off_pi(tu) < 1e-6) {
          analytic = turned;
          u = tu;
          v = tv;
          break;
        }
        turn = -turn;
      }
    }
  }
  Canonical::Face out;
  out.surface = analytic;
  out.middle = gp_Pnt2d(u, v);
  return out;
}

// The analytic surface of a B-spline face, or none. With `seam_away` a
// surface closed round its axis (a cylinder, cone, sphere or torus) is
// turned about that axis so that its seam lies opposite the face's middle
// (mitcad#1849).
std::optional<Canonical::Face> analytic_face(const TopoDS_Face& face, double exact, bool seam_away) {
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    if (BRep_Tool::IsClosed(TopoDS::Edge(edges.Current()), face)) {
      return std::nullopt;
    }
  }
  TopLoc_Location location;
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  if (surface.IsNull()) {
    return std::nullopt;
  }
  if (surface->IsKind(STANDARD_TYPE(Geom_RectangularTrimmedSurface))) {
    surface = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)->BasisSurface();
  }
  if (!spline_surface(surface)) {
    return std::nullopt;
  }
  GeomConvert_SurfToAnaSurf convert(surface);
  occ::handle<Geom_Surface> analytic = convert.ConvertToAnalytical(exact);
  if (analytic.IsNull() || !analytic->IsKind(STANDARD_TYPE(Geom_ElementarySurface)) || convert.Gap() > exact) {
    return std::nullopt;
  }
  return placed(face, surface, analytic, exact, seam_away);
}

// The line or circle of a B-spline edge (an ellipse only where no circle
// lies within the edge's tolerance), or none.
std::optional<Canonical::Edge> analytic_edge(const TopoDS_Edge& edge, double exact) {
  if (BRep_Tool::Degenerated(edge)) {
    return std::nullopt;
  }
  double first = 0.0;
  double last = 0.0;
  TopLoc_Location location;
  occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, location, first, last);
  if (curve.IsNull() || !spline_curve(curve)) {
    return std::nullopt;
  }
  curve = occ::down_cast<Geom_Curve>(curve->Transformed(location.Transformation()));
  GeomConvert_CurveToAnaCurve convert(curve);
  occ::handle<Geom_Curve> analytic;
  Canonical::Edge out;
  const bool done = convert.ConvertToAnalytical(exact, analytic, first, last, out.first, out.last);
  double gap = convert.Gap();
  // OCCT takes the line, circle or ellipse that lies nearest the curve.
  // Along a short arc an ellipse touching the arc's circle can lie a little
  // nearer, well within the tolerance, though the edge is an arc of that
  // circle (mitcad#3885: a letter's notch flat 0.048 mm long on a radius of
  // 55 became an ellipse whose centre lay 1.06 mm off the axis, radii 56.06
  // and 55.53, and the rounding along that edge failed in OCCT's walk; with
  // its circle it builds). So an ellipse is taken only where no circle lies
  // within the edge's own tolerance: where one lies within `exact`, the
  // edge takes that circle; where one lies only within the edge's
  // tolerance, the edge keeps its B-spline.
  if (done && !analytic.IsNull() && analytic->IsKind(STANDARD_TYPE(Geom_Ellipse))) {
    const double own = std::max(exact, BRep_Tool::Tolerance(edge));
    GeomConvert_CurveToAnaCurve to_circle(curve);
    to_circle.SetConvType(GeomConvert_Target);
    to_circle.SetTarget(GeomAbs_Circle);
    occ::handle<Geom_Curve> circle;
    Canonical::Edge on_circle;
    if (to_circle.ConvertToAnalytical(own, circle, first, last, on_circle.first, on_circle.last) &&
        !circle.IsNull() && circle->IsKind(STANDARD_TYPE(Geom_Circle)) && to_circle.Gap() <= own) {
      if (to_circle.Gap() > exact) {
        return std::nullopt;
      }
      analytic = circle;
      out = on_circle;
      gap = to_circle.Gap();
    }
  }
  if (!done || analytic.IsNull() || gap > exact || spline_curve(analytic) || !(out.first < out.last)) {
    return std::nullopt;
  }
  // The ends where the vertices are.
  TopoDS_Vertex start;
  TopoDS_Vertex end;
  TopExp::Vertices(edge, start, end);
  if (start.IsNull() || end.IsNull() || start.IsSame(end)) {
    return std::nullopt;
  }
  const double tolerance = std::max(BRep_Tool::Tolerance(start), BRep_Tool::Tolerance(end)) + exact;
  if (analytic->Value(out.first).Distance(BRep_Tool::Pnt(start)) > tolerance ||
      analytic->Value(out.last).Distance(BRep_Tool::Pnt(end)) > tolerance) {
    return std::nullopt;
  }
  out.curve = analytic;
  return out;
}

bool elementary(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  return !surface.IsNull() && surface->IsKind(STANDARD_TYPE(Geom_ElementarySurface));
}

// `result` with the faces `changed` (indices) on their new surfaces in
// `modification`: the edges of those faces converted where they are lines
// or circles (every face at them analytic), the edges' tolerances covering
// how far they lie from their faces, and the faces' names and the shape's
// notes kept. Null when the modifier fails or a changed face does not check
// valid. (OCCT failures are the caller's to catch.)
ShapePtr modified(const Shape& result, const occ::handle<Canonical>& modification, const std::vector<int>& changed,
                  double exact) {
  // The edges of those faces, where every face at the edge has an
  // analytic surface (the pcurves are then exact projections).
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(result.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  for (const int i : changed) {
    for (TopExp_Explorer edges(result.face(i), TopAbs_EDGE); edges.More(); edges.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
      if (modification->edges.IsBound(edge)) {
        continue;
      }
      const int index = faces_of.FindIndex(edge);
      if (index == 0) {
        continue;
      }
      bool all_analytic = true;
      for (const TopoDS_Shape& face : faces_of(index)) {
        all_analytic = all_analytic && !BRep_Tool::IsClosed(edge, TopoDS::Face(face)) &&
                       (modification->faces.IsBound(face) || elementary(TopoDS::Face(face)));
      }
      if (!all_analytic) {
        continue;
      }
      if (std::optional<Canonical::Edge> analytic = analytic_edge(edge, exact)) {
        modification->edges.Bind(edge, *analytic);
      }
    }
  }
  BRepTools_Modifier modifier(result.occt(), modification);
  if (!modifier.IsDone()) {
    return nullptr;
  }
  // A new edge's tolerance covers how far it lies from its faces' surfaces:
  // an unchanged face's surface can lie off the exact curve by more than
  // the old edge's tolerance (mitcad#339: a stored cone 2.3e-7 off a ring's
  // exact circle, the edge's tolerance 1.7e-7; the cone no longer checked
  // valid).
  {
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> new_faces_of;
    TopExp::MapShapesAndUniqueAncestors(modifier.ModifiedShape(result.occt()), TopAbs_EDGE, TopAbs_FACE,
                                        new_faces_of);
    BRep_Builder builder;
    for (int i = 1; i <= faces_of.Extent(); ++i) {
      // With a wider tolerance (a sweep's sides) also the edges kept on
      // the changed faces: their new pcurves lie as far off their curves
      // as the sweep's surfaces lay off the analytic ones.
      const bool kept_on_changed =
          exact > kExact && std::any_of(faces_of(i).begin(), faces_of(i).end(), [&](const TopoDS_Shape& face) {
            return modification->faces.IsBound(face);
          });
      if (!modification->edges.IsBound(faces_of.FindKey(i)) && !kept_on_changed) {
        continue;
      }
      const TopoDS_Edge edge = TopoDS::Edge(modifier.ModifiedShape(faces_of.FindKey(i)));
      const int index = new_faces_of.FindIndex(edge);
      if (index == 0) {
        continue;
      }
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
      if (curve.IsNull()) {
        continue;
      }
      double deviation = 0.0;
      for (const TopoDS_Shape& face : new_faces_of(index)) {
        double f = 0.0;
        double l = 0.0;
        const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, TopoDS::Face(face), f, l);
        const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(TopoDS::Face(face));
        if (pcurve.IsNull() || surface.IsNull()) {
          continue;
        }
        for (int k = 0; k <= 20; ++k) {
          const double t = first + (last - first) * k / 20.0;
          const gp_Pnt2d uv = pcurve->Value(t);
          deviation = std::max(deviation, surface->Value(uv.X(), uv.Y()).Distance(curve->Value(t)));
        }
      }
      // (The edge is the modifier's new one; its vertices may be the
      // input's, and are left as they are.)
      if (1.1 * deviation > BRep_Tool::Tolerance(edge)) {
        builder.UpdateEdge(edge, 1.1 * deviation);
      }
    }
  }
  for (const int i : changed) {
    if (!BRepCheck_Analyzer(modifier.ModifiedShape(result.face(i))).IsValid()) {
      return nullptr;
    }
  }
  // The other faces of the new edges too (their pcurves are new).
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    if (!modification->edges.IsBound(faces_of.FindKey(i))) {
      continue;
    }
    for (const TopoDS_Shape& face : faces_of(i)) {
      if (!modification->faces.IsBound(face) && !BRepCheck_Analyzer(modifier.ModifiedShape(face)).IsValid()) {
        return nullptr;
      }
    }
  }
  std::vector<Shape::NamedFace> named;
  named.reserve(static_cast<std::size_t>(result.face_count()));
  for (int i = 0; i < result.face_count(); ++i) {
    named.push_back({modifier.ModifiedShape(result.face(i)), result.face_names(i)});
  }
  auto out = std::make_shared<Shape>(modifier.ModifiedShape(result.occt()), named);
  if (out->face_count() != result.face_count()) {
    return nullptr;
  }
  out->set_unified(result.unified());
  out->copy_notes(result);
  return out;
}

} // namespace

ShapePtr canonical_dressup(const Shape& input, const Shape& result, double exact, bool seams_away) {
  try {
    OCC_CATCH_SIGNALS
    const occ::handle<Canonical> modification = new Canonical();
    std::vector<int> changed;
    for (int i = 0; i < result.face_count(); ++i) {
      const TopoDS_Face& face = result.face(i);
      if (input.face_index(face) >= 0) {
        continue;
      }
      if (std::optional<Canonical::Face> analytic = analytic_face(face, exact, seams_away)) {
        modification->faces.Bind(face, *analytic);
        changed.push_back(i);
      }
    }
    if (changed.empty()) {
      return nullptr;
    }
    return modified(result, modification, changed, exact);
  } catch (const Standard_Failure&) {
    return nullptr;
  }
}

ShapePtr exact_surfaces(const Shape& result, const std::vector<ExactSurface>& faces, double exact) {
  try {
    OCC_CATCH_SIGNALS
    const occ::handle<Canonical> modification = new Canonical();
    modification->lines = exact;
    std::vector<int> changed;
    for (const ExactSurface& given : faces) {
      if (given.face < 0 || given.face >= result.face_count() || given.surface.IsNull() ||
          std::find(changed.begin(), changed.end(), given.face) != changed.end()) {
        return nullptr;
      }
      const TopoDS_Face& face = result.face(given.face);
      for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
        if (BRep_Tool::IsClosed(TopoDS::Edge(edges.Current()), face)) {
          return nullptr;
        }
      }
      TopLoc_Location location;
      occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
      if (surface.IsNull()) {
        return nullptr;
      }
      if (surface->IsKind(STANDARD_TYPE(Geom_RectangularTrimmedSurface))) {
        surface = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)->BasisSurface();
      }
      // The given surface in the face's local frame (a copy: placing it may
      // turn it round).
      const occ::handle<Geom_Surface> exact_surface =
          occ::down_cast<Geom_Surface>(given.surface->Transformed(location.Transformation().Inverted()));
      if (exact_surface.IsNull()) {
        return nullptr;
      }
      // The face's own surface lies on the given one, over the face.
      double u0 = 0.0;
      double u1 = 0.0;
      double v0 = 0.0;
      double v1 = 0.0;
      BRepTools::UVBounds(face, u0, u1, v0, v1);
      constexpr int kGrid = 6;
      for (int i = 0; i <= kGrid; ++i) {
        for (int j = 0; j <= kGrid; ++j) {
          const gp_Pnt point = surface->Value(u0 + (u1 - u0) * i / kGrid, v0 + (v1 - v0) * j / kGrid);
          GeomAPI_ProjectPointOnSurf projection(point, exact_surface);
          if (projection.NbPoints() == 0 || projection.LowerDistance() > exact) {
            return nullptr;
          }
        }
      }
      std::optional<Canonical::Face> on = placed(face, surface, exact_surface, exact, true);
      if (!on) {
        return nullptr;
      }
      modification->faces.Bind(face, *on);
      changed.push_back(given.face);
    }
    if (changed.empty()) {
      return nullptr;
    }
    return modified(result, modification, changed, exact);
  } catch (const Standard_Failure&) {
    return nullptr;
  }
}

namespace {

// Faces on a surface of revolution of a circle put on the same spindle
// torus, framed so that the torus' parameters are the revolution's with v
// moved by `shift`: each face's pcurves are its old ones moved by that,
// exactly, and its 3D curves stay. (Projected on the torus they would come
// out wrong: OCCT's projection of a circle on a torus takes a parallel past
// the axis, on the torus' inner part, for one of its outer part, at v = 0
// instead of near pi and half a turn round in u; mitcad#4048.)
class SpindleTori : public BRepTools_Modification {
public:
  struct Face {
    occ::handle<Geom_Surface> surface; // in the face's local frame
    double shift = 0.0;
  };
  ShapeData<Face> faces;

  bool NewSurface(const TopoDS_Face& F, occ::handle<Geom_Surface>& S, TopLoc_Location& L, double& Tol,
                  bool& RevWires, bool& RevFace) override {
    const Face* face = faces.Seek(F);
    if (face == nullptr) {
      return false;
    }
    BRep_Tool::Surface(F, L);
    S = face->surface;
    Tol = BRep_Tool::Tolerance(F);
    RevWires = false;
    RevFace = false;
    return true;
  }

  bool NewCurve(const TopoDS_Edge&, occ::handle<Geom_Curve>&, TopLoc_Location&, double&) override { return false; }

  bool NewPoint(const TopoDS_Vertex&, gp_Pnt&, double&) override { return false; }

  bool NewCurve2d(const TopoDS_Edge& E, const TopoDS_Face& F, const TopoDS_Edge&, const TopoDS_Face&,
                  occ::handle<Geom2d_Curve>& C, double& Tol) override {
    const Face* face = faces.Seek(F);
    if (face == nullptr) {
      return false;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> old = BRep_Tool::CurveOnSurface(E, F, first, last);
    if (old.IsNull()) {
      return false;
    }
    C = occ::down_cast<Geom2d_Curve>(old->Translated(gp_Vec2d(0.0, face->shift)));
    Tol = BRep_Tool::Tolerance(E);
    return !C.IsNull();
  }

  bool NewParameter(const TopoDS_Vertex&, const TopoDS_Edge&, double&, double&) override { return false; }

  GeomAbs_Shape Continuity(const TopoDS_Edge& E, const TopoDS_Face& F1, const TopoDS_Face& F2, const TopoDS_Edge&,
                           const TopoDS_Face&, const TopoDS_Face&) override {
    return BRep_Tool::Continuity(E, F1, F2);
  }
};

// The spindle torus `face` lies on (see spindle_tori), in the face's local
// frame, and the shift of its v from the face's surface's; none for any
// other face.
std::optional<SpindleTori::Face> spindle_torus(const TopoDS_Face& face) {
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    if (BRep_Tool::IsClosed(TopoDS::Edge(edges.Current()), face)) {
      return std::nullopt;
    }
  }
  TopLoc_Location location;
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  if (!surface.IsNull() && surface->IsKind(STANDARD_TYPE(Geom_RectangularTrimmedSurface))) {
    surface = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)->BasisSurface();
  }
  const occ::handle<Geom_SurfaceOfRevolution> revolution = occ::down_cast<Geom_SurfaceOfRevolution>(surface);
  if (revolution.IsNull()) {
    return std::nullopt;
  }
  occ::handle<Geom_Curve> meridian = revolution->BasisCurve();
  if (const occ::handle<Geom_TrimmedCurve> trimmed = occ::down_cast<Geom_TrimmedCurve>(meridian)) {
    meridian = trimmed->BasisCurve();
  }
  const occ::handle<Geom_Circle> circle = occ::down_cast<Geom_Circle>(meridian);
  if (circle.IsNull()) {
    return std::nullopt;
  }
  // The axis in the circle's plane, nearer its centre than its radius, the
  // centre off it (a sphere is left as it is). (Within 1e-9 rad: a sweep's
  // circle is turned with rounding; the points are checked below.)
  const gp_Circ circ = circle->Circ();
  const gp_Ax1 axis = revolution->Axis();
  if (std::abs(circ.Axis().Direction().Dot(axis.Direction())) > 1e-9 ||
      gp_Pln(circ.Location(), circ.Axis().Direction()).Distance(axis.Location()) > Precision::Confusion()) {
    return std::nullopt;
  }
  const gp_Lin line(axis);
  const double major = line.Distance(circ.Location());
  if (major <= Precision::Confusion() || major >= circ.Radius() - Precision::Confusion()) {
    return std::nullopt;
  }
  // The torus about the same axis, centred at the circle's centre's foot on
  // it, its x towards the circle's centre: its u is then the revolution's.
  // The circle's point at t lies at the angle `turn` + t (or `turn` - t when
  // the circle runs the other way round in the plane of x and the axis) from
  // x towards the axis' direction, which is the torus' v (in the other case
  // the torus' frame takes the axis reversed, an indirect one, so that its
  // v is t - `turn` and its normal still the revolution's).
  const gp_Pnt foot = ElCLib::Value(ElCLib::Parameter(line, circ.Location()), line);
  const gp_Dir z = axis.Direction();
  const gp_Dir x(gp_Vec(foot, circ.Location()));
  const gp_Dir xc = circ.XAxis().Direction();
  const gp_Dir yc = circ.YAxis().Direction();
  const double a = xc.Dot(x);
  const double b = xc.Dot(z);
  const double c = yc.Dot(x);
  const double d = yc.Dot(z);
  const double turn = std::atan2(b, a);
  gp_Ax3 frame(foot, z, x);
  double shift = turn;
  if (a * d - b * c < 0.0) {
    frame.ZReverse();
    shift = -turn;
  }
  const occ::handle<Geom_Surface> torus = new Geom_ToroidalSurface(frame, major, circ.Radius());
  // The face's middle at a v in [0, 2pi) (as the kernel's own tori have it).
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  shift -= 2.0 * kPi * std::floor(((v0 + v1) / 2.0 + shift) / (2.0 * kPi));
  // The same points at the same parameters, over the face.
  constexpr int kGrid = 6;
  for (int i = 0; i <= kGrid; ++i) {
    for (int j = 0; j <= kGrid; ++j) {
      const double u = u0 + (u1 - u0) * i / kGrid;
      const double v = v0 + (v1 - v0) * j / kGrid;
      if (surface->Value(u, v).Distance(torus->Value(u, v + shift)) > Precision::Confusion()) {
        return std::nullopt;
      }
    }
  }
  SpindleTori::Face out;
  out.surface = torus;
  out.shift = shift;
  return out;
}

} // namespace

ShapePtr spindle_tori(const Shape& shape, std::string* refused) {
  const auto refuse = [&](const std::string& why) {
    if (refused != nullptr) {
      *refused = why;
    }
    return ShapePtr();
  };
  try {
    OCC_CATCH_SIGNALS
    const occ::handle<SpindleTori> modification = new SpindleTori();
    std::vector<int> changed;
    for (int i = 0; i < shape.face_count(); ++i) {
      if (std::optional<SpindleTori::Face> on = spindle_torus(shape.face(i))) {
        modification->faces.Bind(shape.face(i), *on);
        changed.push_back(i);
      }
    }
    if (changed.empty()) {
      return nullptr;
    }
    BRepTools_Modifier modifier(shape.occt(), modification);
    if (!modifier.IsDone()) {
      return refuse("the kernel did not rebuild the body with the torus");
    }
    for (const int i : changed) {
      if (!BRepCheck_Analyzer(modifier.ModifiedShape(shape.face(i))).IsValid()) {
        return refuse("a face on its torus does not check valid");
      }
    }
    std::vector<Shape::NamedFace> named;
    named.reserve(static_cast<std::size_t>(shape.face_count()));
    for (int i = 0; i < shape.face_count(); ++i) {
      named.push_back({modifier.ModifiedShape(shape.face(i)), shape.face_names(i)});
    }
    auto out = std::make_shared<Shape>(modifier.ModifiedShape(shape.occt()), named);
    if (out->face_count() != shape.face_count()) {
      return refuse("the body on the torus has another number of faces");
    }
    out->set_unified(shape.unified());
    out->copy_notes(shape);
    return out;
  } catch (const Standard_Failure& failure) {
    return refuse(std::string("the kernel failed: ") + failure.what());
  }
}

} // namespace mitcad::geometry::detail
