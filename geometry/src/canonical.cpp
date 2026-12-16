// SPDX-License-Identifier: MIT
#include "canonical.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <memory>
#include <optional>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Status.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRepTools_Modification.hxx>
#include <BRepTools_Modifier.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <ElCLib.hxx>
#include <ElSLib.hxx>
#include <GProp_GProps.hxx>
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
#include <Geom_ConicalSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Ellipse.hxx>
#include <Geom_Plane.hxx>
#include <Geom_ElementarySurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp.hxx>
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

// The tolerances within which a walked face of a fillet or chamfer is taken
// as the analytic surface it lies on (canonical_walked), smallest first:
// OCCT approximates a walked blend within its 3D approximation tolerance,
// 1e-4 at BRepFilletAPI_MakeFillet::SetParams' defaults, 1e-5 and 1e-6 at
// the finer and tighter parameters dressup.cpp builds with where the
// defaults fail (kFinerWalk, kTight). The walked surface is the blend only
// within that tolerance, so an analytic surface within it is the blend as
// closely (mitcad#4834).
constexpr double kWalked[] = {1e-6, 1e-5, 1e-4};

// Whether MITCAD_DRESSUP_TRACE is set (not empty): canonical_walked prints
// a "dressup-trace:" line on standard error for each face it converts or
// leaves, with the faces' names.
bool walked_trace_on() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_DRESSUP_TRACE") != 0 || value == nullptr) {
      return false;
    }
    const bool set = value[0] != '\0';
    std::free(value);
    return set;
#else
    const char* value = std::getenv("MITCAD_DRESSUP_TRACE");
    return value != nullptr && value[0] != '\0';
#endif
  }();
  return on;
}

std::string trace_names(const NameList& names) {
  std::string out = "[";
  for (std::size_t i = 0; i < names.size(); ++i) {
    out += (i == 0 ? "" : ", ") + names[i];
  }
  return out + "]";
}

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

// The parameter u on `surface` (global coordinates) of a point of `face`
// just inside it beside the copy of its seam `edge` that the edge's
// orientation in the face picks: a hundredth of the way across the face
// from that copy towards the other one, which lies a period away (a ring,
// canonical_walked, mitcad#4927). None where its pcurves or the projection
// are missing.
std::optional<double> seam_side(const TopoDS_Edge& edge, const TopoDS_Face& face,
                                const occ::handle<Geom_Surface>& surface) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> own = BRep_Tool::CurveOnSurface(edge, face, first, last);
  double other_first = 0.0;
  double other_last = 0.0;
  const occ::handle<Geom2d_Curve> other =
      BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Reversed()), face, other_first, other_last);
  TopLoc_Location location;
  const occ::handle<Geom_Surface> old = BRep_Tool::Surface(face, location);
  if (own.IsNull() || other.IsNull() || old.IsNull()) {
    return std::nullopt;
  }
  const double middle = 0.5 * (first + last);
  const gp_Pnt2d at = own->Value(middle);
  const gp_Pnt2d across = other->Value(middle);
  gp_Pnt inside = old->Value(at.X() + 0.01 * (across.X() - at.X()), at.Y() + 0.01 * (across.Y() - at.Y()));
  inside.Transform(location.Transformation());
  GeomAPI_ProjectPointOnSurf projection(inside, surface);
  if (projection.NbPoints() == 0) {
    return std::nullopt;
  }
  double u = 0.0;
  double v = 0.0;
  projection.LowerDistanceParameters(u, v);
  return u;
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
    double exact = kExact; // within how far the face's own surface lies on it
    // A ring (a face closed round the surface's axis on its one seam,
    // ring_placed): the surface's seam runs along the face's, and each of
    // the seam's two pcurves lies on the side of the period where the face
    // lies next to it (seam_side).
    bool ring = false;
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
      if (face->ring && BRep_Tool::IsClosed(E, F)) {
        // (Projected, both copies of a ring's seam come out on one line;
        // each goes where the face lies beside it.)
        const std::optional<double> side = seam_side(E, F, surface);
        if (!side) {
          return false;
        }
        reference.SetX(*side);
      }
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

// The angle of `point` about the axis of `revolved` as its parameter u
// counts it (in its frame, which a reversed u makes left-handed); none on
// the axis.
std::optional<double> turn_of(const occ::handle<Geom_ElementarySurface>& revolved, const gp_Pnt& point) {
  const gp_Ax3& frame = revolved->Position();
  const gp_Vec to(frame.Location(), point);
  const double x = to.Dot(gp_Vec(frame.XDirection()));
  const double y = to.Dot(gp_Vec(frame.YDirection()));
  if (std::hypot(x, y) < 1e-9) {
    return std::nullopt;
  }
  return std::atan2(y, x);
}

// The middle of the turn about the axis of `revolved` (the face's local
// frame) that `face` covers, as its parameter u counts it: each edge's
// points' angles followed along the edge into one run, the runs joined
// round the circle, and the middle of what they cover opposite the middle
// of the widest stretch they leave free (a face of a surface of revolution
// that holds no point of the axis covers the angles its edges cover).
// None, with `whole` set, where they cover the whole turn; none where no
// point of an edge lies off the axis.
std::optional<double> covered_middle(const TopoDS_Face& face, const occ::handle<Geom_ElementarySurface>& revolved,
                                     bool& whole) {
  whole = false;
  TopLoc_Location location;
  BRep_Tool::Surface(face, location);
  const gp_Trsf to_local = location.Transformation().Inverted();
  constexpr double kTurn = 2.0 * kPi;
  constexpr int kSamples = 32;
  std::vector<std::pair<double, double>> runs;
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    std::optional<double> previous;
    double low = 0.0;
    double high = 0.0;
    for (int k = 0; k <= kSamples; ++k) {
      const std::optional<double> angle =
          turn_of(revolved, curve.Value(first + (last - first) * k / kSamples).Transformed(to_local));
      if (!angle) {
        continue;
      }
      const double a = previous ? *previous + std::remainder(*angle - *previous, kTurn) : *angle;
      low = previous ? std::min(low, a) : a;
      high = previous ? std::max(high, a) : a;
      previous = a;
    }
    if (previous) {
      if (high - low >= kTurn) {
        whole = true;
        return std::nullopt;
      }
      runs.emplace_back(low, high);
    }
  }
  if (runs.empty()) {
    return std::nullopt;
  }
  // Every run started within one turn from the first run's start; a run
  // past that turn's end covers its start again.
  const double start = runs.front().first;
  std::vector<std::pair<double, double>> round;
  for (const std::pair<double, double>& run : runs) {
    const double shift = std::floor((run.first - start) / kTurn) * kTurn;
    round.emplace_back(run.first - shift, run.second - shift);
    if (run.second - shift > start + kTurn) {
      round.emplace_back(start, run.second - shift - kTurn);
    }
  }
  std::sort(round.begin(), round.end());
  double end = round.front().second;
  double widest = 0.0;
  double free_middle = 0.0;
  const auto stretch = [&](double from, double to) {
    if (to - from > widest) {
      widest = to - from;
      free_middle = 0.5 * (from + to);
    }
  };
  for (std::size_t i = 1; i < round.size(); ++i) {
    if (round[i].first > end) {
      stretch(end, round[i].first);
    }
    end = std::max(end, round[i].second);
  }
  if (end < start + kTurn) {
    stretch(end, start + kTurn);
  }
  if (!(widest > 0.0)) {
    whole = true;
    return std::nullopt;
  }
  return free_middle + kPi;
}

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
  // middle there (a left-handed frame counts the other way). The middle is
  // that of the turn the face's edges cover (covered_middle): a face round
  // most of the turn (a rounding all round a rim but for a notch, round a
  // loop of edges) has its parameters' middle off the middle of its turn,
  // and the seam there ran through the face, an edge beside the notch then
  // placed a turn away (mitcad#4927). A face whose edges cover the whole
  // turn has no place for the seam: none.
  if (seam_away && analytic->IsUPeriodic()) {
    const occ::handle<Geom_ElementarySurface> revolved = occ::down_cast<Geom_ElementarySurface>(analytic);
    const double period = analytic->UPeriod();
    const auto off_pi = [&](double at) {
      const double d = std::remainder(at - kPi, period);
      return std::abs(d);
    };
    // The point that goes to u = pi: the covered turn's middle at the face
    // middle's v, else the face's middle.
    gp_Pnt middle = point;
    double at = u;
    bool by_edges = false;
    if (!revolved.IsNull()) {
      bool whole = false;
      if (const std::optional<double> covered = covered_middle(face, revolved, whole)) {
        at = *covered;
        middle = analytic->Value(at, v);
        by_edges = true;
      } else if (whole) {
        return std::nullopt;
      }
    }
    if (!revolved.IsNull() && off_pi(at) > 1e-9) {
      const gp_Ax1 axis = revolved->Axis();
      double turn = at - kPi;
      for (int attempt = 0; attempt < 2; ++attempt) {
        const occ::handle<Geom_Surface> turned = occ::down_cast<Geom_Surface>(analytic->Rotated(axis, turn));
        if (turned.IsNull()) {
          break;
        }
        GeomAPI_ProjectPointOnSurf projected(middle, turned);
        if (projected.NbPoints() == 0 || projected.LowerDistance() > exact * 10) {
          break;
        }
        double tu = 0.0;
        double tv = 0.0;
        projected.LowerDistanceParameters(tu, tv);
        if (off_pi(tu) < 1e-6) {
          analytic = turned;
          at = tu;
          if (!by_edges) {
            v = tv;
          }
          break;
        }
        turn = -turn;
      }
    }
    if (by_edges) {
      // (The face middle's v on the surface as turned; u the covered
      // turn's middle, where every edge lies within half a turn.)
      GeomAPI_ProjectPointOnSurf projected(point, analytic);
      if (projected.NbPoints() == 0) {
        return std::nullopt;
      }
      double pu = 0.0;
      projected.LowerDistanceParameters(pu, v);
    }
    u = at;
  }
  Canonical::Face out;
  out.surface = analytic;
  out.middle = gp_Pnt2d(u, v);
  return out;
}

// How many edges of `face` are closed on it (seams), and the first of them.
int seams_of(const TopoDS_Face& face, TopoDS_Edge& seam) {
  int count = 0;
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
    if (!BRep_Tool::IsClosed(edge, face) || (!seam.IsNull() && seam.IsSame(edge))) {
      continue;
    }
    if (seam.IsNull()) {
      seam = edge;
    }
    ++count;
  }
  return count;
}

// `analytic` (in the face's local frame) as the new surface of a ring: a
// face closed round the axis of `analytic` (a cylinder, cone, sphere or
// torus) on its one seam `seam`, a rounding or bevel all round a circle
// that the kernel walked as one periodic B-spline (mitcad#4927). Its normal
// turned the old one's way as `placed` turns it, then turned about its axis
// so that its own seam (u = 0) runs along the face's: every point of the
// face's seam lies within ten times `exact` of the surface's seam line, and
// the face's middle is half a turn from it. None where the face's seam does
// not run along that line (a face closed the other way round).
std::optional<Canonical::Face> ring_placed(const TopoDS_Face& face, const TopoDS_Edge& seam,
                                           const occ::handle<Geom_Surface>& surface,
                                           const occ::handle<Geom_Surface>& analytic, double exact) {
  std::optional<Canonical::Face> out = placed(face, surface, analytic, exact, false);
  if (!out || !out->surface->IsUPeriodic()) {
    return std::nullopt;
  }
  const occ::handle<Geom_ElementarySurface> revolved = occ::down_cast<Geom_ElementarySurface>(out->surface);
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(seam, face, first, last);
  if (revolved.IsNull() || pcurve.IsNull() || !(first < last)) {
    return std::nullopt;
  }
  // The seam's points on the face's own surface (its local frame).
  constexpr int kSamples = 8;
  std::vector<gp_Pnt> points;
  for (int k = 0; k <= kSamples; ++k) {
    const gp_Pnt2d uv = pcurve->Value(first + (last - first) * k / kSamples);
    points.push_back(surface->Value(uv.X(), uv.Y()));
  }
  const auto parameters = [](const occ::handle<Geom_Surface>& on, const gp_Pnt& point, double& u, double& v) {
    GeomAPI_ProjectPointOnSurf projection(point, on);
    if (projection.NbPoints() == 0) {
      return false;
    }
    projection.LowerDistanceParameters(u, v);
    return true;
  };
  const double period = out->surface->UPeriod();
  const auto off_zero = [period](double at) { return std::abs(std::remainder(at, period)); };
  const gp_Pnt& on_seam = points[kSamples / 2];
  double u = 0.0;
  double v = 0.0;
  if (!parameters(out->surface, on_seam, u, v)) {
    return std::nullopt;
  }
  occ::handle<Geom_Surface> turned = out->surface;
  if (off_zero(u) > 1e-9) {
    // Turned the way that brings the seam's point to u = 0 (a left-handed
    // frame counts the other way).
    turned.Nullify();
    for (const double turn : {u, -u}) {
      const occ::handle<Geom_Surface> candidate =
          occ::down_cast<Geom_Surface>(out->surface->Rotated(revolved->Axis(), turn));
      double tu = 0.0;
      double tv = 0.0;
      if (!candidate.IsNull() && parameters(candidate, on_seam, tu, tv) && off_zero(tu) < 1e-6) {
        turned = candidate;
        break;
      }
    }
    if (turned.IsNull()) {
      return std::nullopt;
    }
  }
  for (const gp_Pnt& point : points) {
    double tu = 0.0;
    double tv = 0.0;
    if (!parameters(turned, point, tu, tv) || turned->Value(0.0, tv).Distance(point) > 10.0 * exact) {
      return std::nullopt;
    }
  }
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  double mu = 0.0;
  double mv = 0.0;
  if (!parameters(turned, surface->Value(0.5 * (u0 + u1), 0.5 * (v0 + v1)), mu, mv)) {
    return std::nullopt;
  }
  out->surface = turned;
  out->middle = gp_Pnt2d(0.5 * period, mv);
  out->ring = true;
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
  std::optional<Canonical::Face> out = placed(face, surface, analytic, exact, seam_away);
  if (out) {
    out->exact = exact;
  }
  return out;
}

// The analytic surface of a walked B-spline face (canonical_walked): the
// one within 1e-7 as analytic_face gives it, else the surface of revolution
// about one of `axes` (the axes of the faces beside it) that it lies on
// nearest (revolution_on_axis), within the smallest of kWalked that holds
// it; none when none lies within the largest. (OCCT's recognition builds a
// torus from three of the surface's circles a third of the face apart, so
// an approximation's deviation of a few 1e-5 in one of them tilts or moves
// the torus by more than the tolerance; a fit of all the face's points in
// the meridian of a known axis is not thrown off so.) Else the cylinder
// along one of those axes or a straight edge of the face that it lies on
// nearest (cylinder_along: a rounding of a straight edge between two
// cylinders side by side, mitcad#4927). A new cylinder, cone, sphere or
// torus has its seam opposite the face's middle; a ring (a face closed round
// the axis on its one seam, mitcad#4927) has the surface's seam along its
// own (ring_placed). With `why` (the trace) a face it leaves says there why.
std::optional<Canonical::Face> walked_face(const TopoDS_Face& face, const std::vector<gp_Ax1>& axes,
                                           std::string* why) {
  TopoDS_Edge seam;
  const int seams = seams_of(face, seam);
  if (seams == 0) {
    if (std::optional<Canonical::Face> exact = analytic_face(face, kExact, false)) {
      return exact;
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
  if (seams > 1) {
    if (why != nullptr) {
      *why = "it is closed on more than one seam";
    }
    return std::nullopt;
  }
  // The directions of those axes and of the face's straight edges, each
  // once, for a cylinder along them.
  std::vector<gp_Dir> directions;
  const auto add_direction = [&directions](const gp_Dir& direction) {
    if (std::none_of(directions.begin(), directions.end(),
                     [&](const gp_Dir& known) { return known.IsParallel(direction, 1e-9); })) {
      directions.push_back(direction);
    }
  };
  for (const gp_Ax1& axis : axes) {
    add_direction(axis.Direction());
  }
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
    if (!BRep_Tool::Degenerated(edge)) {
      const BRepAdaptor_Curve curve(edge);
      if (curve.GetType() == GeomAbs_Line) {
        add_direction(curve.Line().Direction());
      }
    }
  }
  constexpr double kWidest = kWalked[sizeof(kWalked) / sizeof(kWalked[0]) - 1];
  // The surface it lies on nearest within `widest` (and how near).
  const auto nearest_within = [&](double widest, double& nearest) {
    occ::handle<Geom_Surface> best;
    nearest = widest;
    for (const gp_Ax1& axis : axes) {
      double deviation = 0.0;
      const occ::handle<Geom_Surface> revolved = revolution_on_axis(face, axis, widest, &deviation);
      if (!revolved.IsNull() && deviation <= nearest) {
        best = revolved;
        nearest = deviation;
      }
    }
    for (const gp_Dir& direction : directions) {
      double deviation = 0.0;
      const occ::handle<Geom_Surface> along = cylinder_along(face, direction, widest, &deviation);
      if (!along.IsNull() && deviation < nearest) {
        best = along;
        nearest = deviation;
      }
    }
    return best;
  };
  double nearest = kWidest;
  const occ::handle<Geom_Surface> best = nearest_within(kWidest, nearest);
  if (best.IsNull()) {
    if (why != nullptr) {
      if (directions.empty()) {
        *why = "no cylinder, cone or torus beside it gives an axis, and none of its edges is straight";
      } else {
        // (How near the nearest lies, for the trace alone.)
        constexpr double kLooked = 1e-2;
        double off = kLooked;
        const occ::handle<Geom_Surface> nearer = nearest_within(kLooked, off);
        char text[256];
        std::snprintf(text, sizeof(text),
                      "it lies on no surface about the %zu axes and %zu directions beside it within %g; %s%s%.3g",
                      axes.size(), directions.size(), kWidest, nearer.IsNull() ? "none within " : "the nearest a ",
                      nearer.IsNull() ? "" : (std::string(nearer->DynamicType()->Name()) + " ").c_str(),
                      nearer.IsNull() ? kLooked : off);
        *why = text;
      }
    }
    return std::nullopt;
  }
  double within = kWidest;
  for (const double step : kWalked) {
    if (nearest <= step) {
      within = step;
      break;
    }
  }
  occ::handle<Geom_Surface> local = best;
  if (!location.IsIdentity()) {
    local = occ::down_cast<Geom_Surface>(best->Transformed(location.Transformation().Inverted()));
  }
  std::optional<Canonical::Face> out =
      seam.IsNull() ? placed(face, surface, local, within, true) : ring_placed(face, seam, surface, local, within);
  if (out) {
    out->exact = within;
  } else if (why != nullptr) {
    *why = std::string("its ") + local->DynamicType()->Name() + " within " + std::to_string(within) +
           (seam.IsNull() ? " did not take the face's middle" : " has no seam line along the face's seam");
  }
  return out;
}

// Least squares of a circle in a plane through points (x, y): the centre
// (a, b) and radius r of the circle nearest them (the algebraic fit, then
// a few steps of the geometric one), and how far the farthest point lies
// off it. False where the points do not fix a circle.
bool fit_circle(const std::vector<double>& xs, const std::vector<double>& ys, double& a, double& b, double& r,
                double& farthest) {
  const std::size_t n = xs.size();
  if (n < 3) {
    return false;
  }
  double mx = 0.0;
  double my = 0.0;
  for (std::size_t i = 0; i < n; ++i) {
    mx += xs[i];
    my += ys[i];
  }
  mx /= static_cast<double>(n);
  my /= static_cast<double>(n);
  // Solves the 3 x 3 system m p = v (Cramer's rule); false where singular.
  const auto solve3 = [](const double m[3][3], const double v[3], double p[3]) {
    const auto det = [](const double q[3][3]) {
      return q[0][0] * (q[1][1] * q[2][2] - q[1][2] * q[2][1]) - q[0][1] * (q[1][0] * q[2][2] - q[1][2] * q[2][0]) +
             q[0][2] * (q[1][0] * q[2][1] - q[1][1] * q[2][0]);
    };
    const double d = det(m);
    if (!(std::abs(d) > 1e-300)) {
      return false;
    }
    for (int k = 0; k < 3; ++k) {
      double q[3][3];
      for (int i = 0; i < 3; ++i) {
        for (int j = 0; j < 3; ++j) {
          q[i][j] = j == k ? v[i] : m[i][j];
        }
      }
      p[k] = det(q) / d;
    }
    return true;
  };
  // x^2 + y^2 + D x + E y + F = 0 about the points' middle.
  double m[3][3] = {{0.0, 0.0, 0.0}, {0.0, 0.0, 0.0}, {0.0, 0.0, 0.0}};
  double v[3] = {0.0, 0.0, 0.0};
  for (std::size_t i = 0; i < n; ++i) {
    const double x = xs[i] - mx;
    const double y = ys[i] - my;
    const double row[3] = {x, y, 1.0};
    const double rhs = -(x * x + y * y);
    for (int j = 0; j < 3; ++j) {
      for (int k = 0; k < 3; ++k) {
        m[j][k] += row[j] * row[k];
      }
      v[j] += row[j] * rhs;
    }
  }
  double p[3] = {0.0, 0.0, 0.0};
  if (!solve3(m, v, p)) {
    return false;
  }
  double ca = -p[0] / 2.0;
  double cb = -p[1] / 2.0;
  const double rr = ca * ca + cb * cb - p[2];
  if (!(rr > 0.0)) {
    return false;
  }
  double cr = std::sqrt(rr);
  // The geometric fit from there (Gauss-Newton on the distances).
  for (int step = 0; step < 8; ++step) {
    double g[3][3] = {{0.0, 0.0, 0.0}, {0.0, 0.0, 0.0}, {0.0, 0.0, 0.0}};
    double h[3] = {0.0, 0.0, 0.0};
    for (std::size_t i = 0; i < n; ++i) {
      const double dx = xs[i] - mx - ca;
      const double dy = ys[i] - my - cb;
      const double d = std::hypot(dx, dy);
      if (!(d > 0.0)) {
        return false;
      }
      const double jac[3] = {-dx / d, -dy / d, -1.0};
      const double res = d - cr;
      for (int j = 0; j < 3; ++j) {
        for (int k = 0; k < 3; ++k) {
          g[j][k] += jac[j] * jac[k];
        }
        h[j] -= jac[j] * res;
      }
    }
    double delta[3] = {0.0, 0.0, 0.0};
    if (!solve3(g, h, delta)) {
      break;
    }
    ca += delta[0];
    cb += delta[1];
    cr += delta[2];
    if (std::abs(delta[0]) + std::abs(delta[1]) + std::abs(delta[2]) < 1e-15 * (1.0 + cr)) {
      break;
    }
  }
  farthest = 0.0;
  for (std::size_t i = 0; i < n; ++i) {
    farthest = std::max(farthest, std::abs(std::hypot(xs[i] - mx - ca, ys[i] - my - cb) - cr));
  }
  a = ca + mx;
  b = cb + my;
  r = cr;
  return cr > 0.0;
}

// Total least squares of a line through points (x, y): a point on it (the
// points' middle), its direction, and how far the farthest point lies off
// it.
void fit_line(const std::vector<double>& xs, const std::vector<double>& ys, double& mx, double& my, double& dx,
              double& dy, double& farthest) {
  const std::size_t n = xs.size();
  mx = 0.0;
  my = 0.0;
  for (std::size_t i = 0; i < n; ++i) {
    mx += xs[i];
    my += ys[i];
  }
  mx /= static_cast<double>(std::max<std::size_t>(n, 1));
  my /= static_cast<double>(std::max<std::size_t>(n, 1));
  double sxx = 0.0;
  double syy = 0.0;
  double sxy = 0.0;
  for (std::size_t i = 0; i < n; ++i) {
    sxx += (xs[i] - mx) * (xs[i] - mx);
    syy += (ys[i] - my) * (ys[i] - my);
    sxy += (xs[i] - mx) * (ys[i] - my);
  }
  const double angle = 0.5 * std::atan2(2.0 * sxy, sxx - syy);
  dx = std::cos(angle);
  dy = std::sin(angle);
  farthest = 0.0;
  for (std::size_t i = 0; i < n; ++i) {
    farthest = std::max(farthest, std::abs(-(xs[i] - mx) * dy + (ys[i] - my) * dx));
  }
}

// The axes of the cylinders, cones and tori among `faces` (each once).
void add_axes(const NCollection_List<TopoDS_Shape>& faces, const TopoDS_Shape& except, std::vector<gp_Ax1>& axes) {
  for (const TopoDS_Shape& other : faces) {
    if (other.IsSame(except)) {
      continue;
    }
    const BRepAdaptor_Surface surface(TopoDS::Face(other), false);
    gp_Ax1 axis;
    switch (surface.GetType()) {
    case GeomAbs_Cylinder:
      axis = surface.Cylinder().Axis();
      break;
    case GeomAbs_Cone:
      axis = surface.Cone().Axis();
      break;
    case GeomAbs_Torus:
      axis = surface.Torus().Axis();
      break;
    default:
      continue;
    }
    const bool known = std::any_of(axes.begin(), axes.end(), [&](const gp_Ax1& a) {
      return a.IsCoaxial(axis, 1e-9, Precision::Confusion()) || a.IsCoaxial(axis.Reversed(), 1e-9, Precision::Confusion());
    });
    if (!known) {
      axes.push_back(axis);
    }
  }
}

// Whether the surface of `face` lies within `within` of `surface` (global
// coordinates) over the face: a grid over its parameter bounds.
bool lies_on(const TopoDS_Face& face, const occ::handle<Geom_Surface>& surface, double within) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface own(face, false);
  constexpr int kGrid = 8;
  for (int i = 0; i <= kGrid; ++i) {
    for (int j = 0; j <= kGrid; ++j) {
      const gp_Pnt point = own.Value(u0 + (u1 - u0) * i / kGrid, v0 + (v1 - v0) * j / kGrid);
      GeomAPI_ProjectPointOnSurf projection(point, surface);
      if (projection.NbPoints() == 0 || projection.LowerDistance() > within) {
        return false;
      }
    }
  }
  return true;
}

// The surface of a face in global coordinates.
occ::handle<Geom_Surface> global_surface(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  if (surface.IsNull() || location.IsIdentity()) {
    return surface;
  }
  return occ::down_cast<Geom_Surface>(surface->Transformed(location.Transformation()));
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

// The problems BRepCheck finds in `shape` and its sub-shapes, each kind once
// ("EDGE BRepCheck_InvalidCurveOnSurface, VERTEX ..."), for the trace.
std::string check_problems(const TopoDS_Shape& shape) {
  const BRepCheck_Analyzer analyzer(shape);
  std::vector<std::string> seen;
  const auto add = [&seen](const char* kind, const NCollection_List<BRepCheck_Status>& statuses) {
    for (const BRepCheck_Status status : statuses) {
      if (status == BRepCheck_NoError) {
        continue;
      }
      std::ostringstream text;
      BRepCheck::Print(status, text);
      std::string name = std::string(kind) + " " + text.str();
      name.erase(std::remove(name.begin(), name.end(), '\n'), name.end());
      if (std::find(seen.begin(), seen.end(), name) == seen.end()) {
        seen.push_back(name);
      }
    }
  };
  const std::pair<TopAbs_ShapeEnum, const char*> kinds[] = {
      {TopAbs_VERTEX, "VERTEX"}, {TopAbs_EDGE, "EDGE"}, {TopAbs_WIRE, "WIRE"}, {TopAbs_FACE, "FACE"}};
  for (const auto& kind : kinds) {
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> map;
    TopExp::MapShapes(shape, kind.first, map);
    for (int i = 1; i <= map.Extent(); ++i) {
      const occ::handle<BRepCheck_Result>& result = analyzer.Result(map(i));
      if (result.IsNull()) {
        continue;
      }
      add(kind.second, result->Status());
      for (result->InitContextIterator(); result->MoreShapeInContext(); result->NextShapeInContext()) {
        add(kind.second, result->StatusOnShape());
      }
    }
  }
  std::string out;
  for (const std::string& name : seen) {
    out += (out.empty() ? "" : ", ") + name;
  }
  return out.empty() ? "no problem named" : out;
}

// `result` with the faces `changed` (indices) on their new surfaces in
// `modification`: the edges of those faces converted where they are lines
// or circles (every face at them analytic), the edges' tolerances covering
// how far they lie from their faces, and the faces' names and the shape's
// notes kept. Null when the modifier fails or a changed face does not check
// valid. (OCCT failures are the caller's to catch.) An edge is taken as a
// line or circle within `exact`, or within the tolerance of a changed face
// at it where that is wider (Canonical::Face::exact, canonical_walked); the
// vertices of such an edge then cover how far its new curve and pcurves end
// from them. With `refused`, a null result says there what failed (the
// face's names and its problems, for the trace).
ShapePtr modified(const Shape& result, const occ::handle<Canonical>& modification, const std::vector<int>& changed,
                  double exact, std::string* refused = nullptr) {
  // The edges of those faces, where every face at the edge has an
  // analytic surface (the pcurves are then exact projections).
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(result.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  // How far the edge may lie from its line or circle: `exact`, or the
  // widest tolerance of a changed face at it.
  const auto within_at = [&](const NCollection_List<TopoDS_Shape>& faces) {
    double within = exact;
    for (const TopoDS_Shape& face : faces) {
      if (const Canonical::Face* changed_face = modification->faces.Seek(face)) {
        within = std::max(within, changed_face->exact);
      }
    }
    return within;
  };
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
      if (std::optional<Canonical::Edge> analytic = analytic_edge(edge, within_at(faces_of(index)))) {
        modification->edges.Bind(edge, *analytic);
      }
    }
  }
  BRepTools_Modifier modifier(result.occt(), modification);
  if (!modifier.IsDone()) {
    if (refused != nullptr) {
      *refused = "the modifier failed";
    }
    return nullptr;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> old_vertices;
  TopExp::MapShapes(result.occt(), TopAbs_VERTEX, old_vertices);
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
          within_at(faces_of(i)) > kExact &&
          std::any_of(faces_of(i).begin(), faces_of(i).end(),
                      [&](const TopoDS_Shape& face) { return modification->faces.IsBound(face); });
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
      // Within a walk's tolerance (canonical_walked) the new curve and
      // pcurves end as far from the vertex the kernel put there, up to
      // 1e-4, and BRepCheck finds the vertex off them where its tolerance is
      // the kernel's (the eight bevels of a chamfered outline's arcs, a
      // rounding's ball corners: the converted body did not check valid,
      // mitcad#4927). A vertex the modifier made anew covers that distance;
      // the result's own vertices (also the input's) are left as they are.
      if (within_at(faces_of(i)) > kExact) {
        for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
          if (vertex.IsNull() || old_vertices.Contains(vertex)) {
            continue;
          }
          const double t = BRep_Tool::Parameter(vertex, edge);
          const gp_Pnt at = BRep_Tool::Pnt(vertex);
          double off = curve->Value(t).Distance(at);
          for (const TopoDS_Shape& face : new_faces_of(index)) {
            double f = 0.0;
            double l = 0.0;
            const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, TopoDS::Face(face), f, l);
            const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(TopoDS::Face(face));
            if (pcurve.IsNull() || surface.IsNull()) {
              continue;
            }
            const gp_Pnt2d uv = pcurve->Value(t);
            off = std::max(off, surface->Value(uv.X(), uv.Y()).Distance(at));
          }
          if (1.1 * off > BRep_Tool::Tolerance(vertex)) {
            builder.UpdateVertex(vertex, 1.1 * off);
          }
        }
      }
    }
  }
  // A walk's conversion (canonical_walked) keeps every face it touches as
  // large as it was, within a hundredth: a face whose surface moves by up
  // to 1e-4 changes its area by far less, a face with an edge's pcurve put
  // a turn away (the seam through the face) by about the whole turn's strip
  // or more; BRepCheck finds such a face valid (mitcad#4927: a rim's
  // rounding but for a notch, a rounding round a loop, the volume of the
  // body several hundred mm3 off).
  const bool walked = std::any_of(changed.begin(), changed.end(), [&](int i) {
    const Canonical::Face* face = modification->faces.Seek(result.face(i));
    return face != nullptr && face->exact > kExact;
  });
  const auto area_of = [](const TopoDS_Shape& face) {
    GProp_GProps properties;
    BRepGProp::SurfaceProperties(face, properties);
    return properties.Mass();
  };
  const auto area_kept = [&](const TopoDS_Shape& face, std::string& problem) {
    if (!walked) {
      return true;
    }
    const double before = area_of(face);
    const double after = area_of(modifier.ModifiedShape(face));
    if (std::abs(after - before) <= 0.01 * std::abs(before) + 1e-9) {
      return true;
    }
    char text[128];
    std::snprintf(text, sizeof(text), "its area went from %.6g to %.6g", before, after);
    problem = text;
    return false;
  };
  std::string problem;
  for (const int i : changed) {
    if (!BRepCheck_Analyzer(modifier.ModifiedShape(result.face(i))).IsValid()) {
      if (refused != nullptr) {
        *refused = trace_names(result.face_names(i)) + " converted: " +
                   check_problems(modifier.ModifiedShape(result.face(i)));
      }
      return nullptr;
    }
    if (!area_kept(result.face(i), problem)) {
      if (refused != nullptr) {
        *refused = trace_names(result.face_names(i)) + " converted: " + problem;
      }
      return nullptr;
    }
  }
  // The other faces of the new edges too (their pcurves are new), each once.
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> beside;
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    if (!modification->edges.IsBound(faces_of.FindKey(i))) {
      continue;
    }
    for (const TopoDS_Shape& face : faces_of(i)) {
      if (modification->faces.IsBound(face) || beside.Contains(face)) {
        continue;
      }
      beside.Add(face);
      const bool valid = BRepCheck_Analyzer(modifier.ModifiedShape(face)).IsValid();
      if (!valid || !area_kept(face, problem)) {
        if (refused != nullptr) {
          const int at = result.face_index(TopoDS::Face(face));
          *refused = (at >= 0 ? trace_names(result.face_names(at)) : std::string("[]")) +
                     " beside a converted one: " + (valid ? problem : check_problems(modifier.ModifiedShape(face)));
        }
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
    if (refused != nullptr) {
      *refused = "the converted body has another number of faces";
    }
    return nullptr;
  }
  // A walk's conversion keeps the solid's volume too: a surface within e of
  // a face of area A moves the volume by at most e * A, but where the edges
  // stay up to e off the new surface along a long rim far from the origin
  // the faces no longer close the volume and it moves by about the gap's
  // strip times the distance from the origin (mitcad#4927: the bevel of a
  // rim 500 mm out, a cone within 1e-5, the volume 0.11 mm3 or 9e-5 of the
  // whole up). Allowed: twice what the fits explain, and 1e-5 of the whole.
  if (walked && TopExp_Explorer(result.occt(), TopAbs_SOLID).More()) {
    double moved = 0.0;
    for (const int i : changed) {
      const Canonical::Face* face = modification->faces.Seek(result.face(i));
      const double within = face != nullptr ? std::max(face->exact, exact) : exact;
      moved += within * std::abs(area_of(result.face(i)));
    }
    GProp_GProps before;
    GProp_GProps after;
    BRepGProp::VolumeProperties(result.occt(), before);
    BRepGProp::VolumeProperties(out->occt(), after);
    if (std::abs(after.Mass() - before.Mass()) > 2.0 * moved + 1e-5 * std::abs(before.Mass()) + 1e-9) {
      if (refused != nullptr) {
        char text[160];
        std::snprintf(text, sizeof(text), "the volume went from %.6f to %.6f, more than the fitted surfaces explain",
                      before.Mass(), after.Mass());
        *refused = text;
      }
      return nullptr;
    }
  }
  out->set_unified(result.unified());
  out->copy_notes(result);
  return out;
}

} // namespace

occ::handle<Geom_Surface> revolution_on_axis(const TopoDS_Face& face, const gp_Ax1& axis, double within,
                                             double* deviation) {
  // The face's points (a grid over its parameter bounds) in the axis's
  // meridian: (distance from the axis, height along it).
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface own(face, false);
  const gp_Pnt origin = axis.Location();
  const gp_Vec along(axis.Direction());
  constexpr int kGrid = 12;
  std::vector<double> rho;
  std::vector<double> height;
  rho.reserve((kGrid + 1) * (kGrid + 1));
  height.reserve((kGrid + 1) * (kGrid + 1));
  for (int i = 0; i <= kGrid; ++i) {
    for (int j = 0; j <= kGrid; ++j) {
      const gp_Vec to(origin, own.Value(u0 + (u1 - u0) * i / kGrid, v0 + (v1 - v0) * j / kGrid));
      const double h = to.Dot(along);
      rho.push_back((to - along * h).Magnitude());
      height.push_back(h);
    }
  }
  // A line in the meridian: a cylinder, a cone or a plane square to the axis.
  double lx = 0.0;
  double ly = 0.0;
  double ldx = 0.0;
  double ldy = 0.0;
  double line_off = 0.0;
  fit_line(rho, height, lx, ly, ldx, ldy, line_off);
  // A circle in the meridian: a torus, or a sphere with its centre on the axis.
  double ca = 0.0;
  double cb = 0.0;
  double cr = 0.0;
  double circle_off = 0.0;
  const bool circle = fit_circle(rho, height, ca, cb, cr, circle_off);
  occ::handle<Geom_Surface> out;
  double off = 0.0;
  constexpr double kFlat = 1e-12;
  if (line_off <= within && (!circle || line_off <= circle_off)) {
    off = line_off;
    // (rho, h) = (lx, ly) + t (ldx, ldy).
    if (std::abs(ldx) <= kFlat) {
      if (lx > within) {
        out = new Geom_CylindricalSurface(gp_Ax3(origin.Translated(along * ly), axis.Direction()), lx);
      }
    } else if (std::abs(ldy) <= kFlat) {
      out = new Geom_Plane(gp_Ax3(origin.Translated(along * ly), axis.Direction()));
    } else {
      // The radius grows along the frame's axis by tan(angle): the axis's
      // direction turned where it shrinks along it.
      gp_Dir direction = axis.Direction();
      double slope = ldx / ldy;
      if (slope < 0.0) {
        direction.Reverse();
        slope = -slope;
      }
      const double angle = std::atan(slope);
      if (angle > 1e-9 && angle < kPi / 2.0 - 1e-9 && lx > 0.0) {
        out = new Geom_ConicalSurface(gp_Ax3(origin.Translated(along * ly), direction), angle, lx);
      }
    }
  } else if (circle && circle_off <= within && cr > within) {
    off = circle_off;
    const gp_Ax3 frame(origin.Translated(along * cb), axis.Direction());
    if (std::abs(ca) <= within) {
      out = new Geom_SphericalSurface(frame, cr);
    } else if (ca > cr + Precision::Confusion()) {
      out = new Geom_ToroidalSurface(frame, ca, cr);
    }
  }
  if (out.IsNull() || !lies_on(face, out, within)) {
    return occ::handle<Geom_Surface>();
  }
  if (deviation != nullptr) {
    *deviation = off;
  }
  return out;
}

occ::handle<Geom_Surface> cylinder_along(const TopoDS_Face& face, const gp_Dir& direction, double within,
                                         double* deviation) {
  // The face's points (a grid over its parameter bounds) seen along the
  // direction: their coordinates in a plane square to it.
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface own(face, false);
  const gp_Ax3 frame(gp::Origin(), direction);
  const gp_Vec x(frame.XDirection());
  const gp_Vec y(frame.YDirection());
  constexpr int kGrid = 12;
  std::vector<double> xs;
  std::vector<double> ys;
  xs.reserve((kGrid + 1) * (kGrid + 1));
  ys.reserve((kGrid + 1) * (kGrid + 1));
  for (int i = 0; i <= kGrid; ++i) {
    for (int j = 0; j <= kGrid; ++j) {
      const gp_Vec to(own.Value(u0 + (u1 - u0) * i / kGrid, v0 + (v1 - v0) * j / kGrid).XYZ());
      xs.push_back(to.Dot(x));
      ys.push_back(to.Dot(y));
    }
  }
  // Points on a line seen so lie on a plane along the direction, not on a
  // cylinder (a circle through them would be as large as the fit allows).
  double lx = 0.0;
  double ly = 0.0;
  double ldx = 0.0;
  double ldy = 0.0;
  double line_off = 0.0;
  fit_line(xs, ys, lx, ly, ldx, ldy, line_off);
  double a = 0.0;
  double b = 0.0;
  double r = 0.0;
  double off = 0.0;
  if (!(line_off > within) || !fit_circle(xs, ys, a, b, r, off) || off > within || !(r > within)) {
    return occ::handle<Geom_Surface>();
  }
  const gp_Pnt centre = gp::Origin().Translated(x * a + y * b);
  const occ::handle<Geom_Surface> out = new Geom_CylindricalSurface(gp_Ax3(centre, direction), r);
  if (!lies_on(face, out, within)) {
    return occ::handle<Geom_Surface>();
  }
  if (deviation != nullptr) {
    *deviation = off;
  }
  return out;
}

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

ShapePtr canonical_walked(const Shape& input, const Shape& result) {
  try {
    OCC_CATCH_SIGNALS
    const occ::handle<Canonical> modification = new Canonical();
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
    TopExp::MapShapesAndUniqueAncestors(result.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
    // The surfaces of the input's faces: a face of the result on one of them
    // is an input face the dressup trimmed (a thread's flank cut back at a
    // rounding), not one it made; a short piece of such a free-form surface
    // can lie within the walk's tolerance of a cylinder or cone, and is left
    // as it is.
    const auto basis = [](const TopoDS_Face& face) {
      TopLoc_Location location;
      occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
      while (!surface.IsNull() && surface->IsKind(STANDARD_TYPE(Geom_RectangularTrimmedSurface))) {
        surface = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)->BasisSurface();
      }
      return surface.get();
    };
    std::vector<const Geom_Surface*> inputs;
    inputs.reserve(static_cast<std::size_t>(input.face_count()));
    for (int i = 0; i < input.face_count(); ++i) {
      inputs.push_back(basis(input.face(i)));
    }
    std::sort(inputs.begin(), inputs.end());
    const auto of_input = [&](const TopoDS_Face& face) {
      return input.face_index(face) >= 0 || std::binary_search(inputs.begin(), inputs.end(), basis(face));
    };
    const auto names_of = [&](const TopoDS_Face& face) {
      const int at = result.face_index(face);
      return at >= 0 ? trace_names(result.face_names(at)) : std::string("[]");
    };
    const bool trace = walked_trace_on();
    std::vector<int> changed;
    bool wider = false;
    for (int i = 0; i < result.face_count(); ++i) {
      const TopoDS_Face& face = result.face(i);
      if (of_input(face)) {
        continue;
      }
      // The axes of the faces beside it; a face that lies on the surface
      // of an input face beside it (a sliver the dressup left along an
      // edge of the bore it rounds) is left as it is: on that surface it
      // would be joined into the input face, its own name and the names of
      // the edges round it merged into that face's.
      std::vector<gp_Ax1> axes;
      std::string on_input;
      for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More() && on_input.empty(); edges.Next()) {
        const int index = faces_of.FindIndex(edges.Current());
        if (index == 0) {
          continue;
        }
        add_axes(faces_of(index), face, axes);
        for (const TopoDS_Shape& other : faces_of(index)) {
          const TopoDS_Face& beside = TopoDS::Face(other);
          if (!other.IsSame(face) && of_input(beside) && elementary(beside) &&
              lies_on(face, global_surface(beside), kWalked[sizeof(kWalked) / sizeof(kWalked[0]) - 1])) {
            on_input = names_of(beside);
            break;
          }
        }
      }
      if (!on_input.empty()) {
        if (trace) {
          std::fprintf(stderr, "dressup-trace: walked face %s left: it lies on the input face %s\n",
                       names_of(face).c_str(), on_input.c_str());
        }
        continue;
      }
      std::string why;
      if (std::optional<Canonical::Face> analytic = walked_face(face, axes, trace ? &why : nullptr)) {
        wider = wider || analytic->exact > kExact;
        modification->faces.Bind(face, *analytic);
        changed.push_back(i);
      } else if (trace && !why.empty()) {
        std::fprintf(stderr, "dressup-trace: walked face %s left: %s\n", names_of(face).c_str(), why.c_str());
      }
    }
    if (!wider) {
      return nullptr;
    }
    // Pieces of a blend that the kernel started anew where the blend's
    // contact passes from one face of the body onto another (at an end of
    // the edge between them two other faces meet that do not lie on one
    // surface: a chamfer along a bore's edge crossing from one piece of a
    // thread's flank onto the next) stay apart, as the bodies the files
    // store keep them and as the join of faces on one surface keeps such
    // pieces of a rounding (face_join.hpp, mitcad#4542). Converted on their
    // own, two such pieces of one cone lie on one surface within the walk's
    // tolerance and could be joined, the face holding both pieces' names
    // and the edges round it renamed (a later rounding along the bore's
    // edge then named after the renamed edge): a converted face lying on a
    // piece beside it across such an edge (converted, or one the dressup
    // made analytic) keeps the kernel's surface, and so does that piece
    // where it was converted.
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_at;
    TopExp::MapShapesAndUniqueAncestors(result.occt(), TopAbs_VERTEX, TopAbs_FACE, faces_at);
    const auto one_surface = [](const TopoDS_Face& a, const TopoDS_Face& b) {
      if (!elementary(a) || !elementary(b)) {
        return false;
      }
      const occ::handle<Geom_Surface> on = global_surface(b);
      return global_surface(a)->DynamicType() == on->DynamicType() && lies_on(a, on, kWalked[0]);
    };
    const auto contact_changes = [&](const TopoDS_Edge& edge, const TopoDS_Face& a, const TopoDS_Face& b) {
      for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
        const int at = vertex.IsNull() ? 0 : faces_at.FindIndex(vertex);
        if (at == 0) {
          continue;
        }
        std::vector<TopoDS_Face> others;
        for (const TopoDS_Shape& other : faces_at(at)) {
          if (other.IsSame(a) || other.IsSame(b) ||
              std::any_of(others.begin(), others.end(), [&](const TopoDS_Face& f) { return f.IsSame(other); })) {
            continue;
          }
          others.push_back(TopoDS::Face(other));
        }
        for (std::size_t p = 0; p < others.size(); ++p) {
          for (std::size_t q = p + 1; q < others.size(); ++q) {
            if (!one_surface(others[p], others[q])) {
              return true;
            }
          }
        }
      }
      return false;
    };
    const auto converted_global = [](const TopoDS_Face& face, const Canonical::Face& analytic) {
      TopLoc_Location at;
      BRep_Tool::Surface(face, at);
      occ::handle<Geom_Surface> surface = analytic.surface;
      if (!at.IsIdentity()) {
        surface = occ::down_cast<Geom_Surface>(surface->Transformed(at.Transformation()));
      }
      return surface;
    };
    // Two pieces of one chamfer feature (a name `…:chamfer(…)` of the same
    // feature on both faces): a bevel stays in the pieces the kernel made
    // it in (a rim's bevel in two pieces at the cylinder's seam, each
    // named after the contour's first edge, mitcad#3780); only the pieces
    // of a rounding are joined.
    const auto chamfer_features = [&](const TopoDS_Face& face) {
      std::vector<std::string> features;
      const int at = result.face_index(face);
      if (at >= 0) {
        for (const std::string& name : result.face_names(at)) {
          if (name.find(":chamfer(") != std::string::npos) {
            features.push_back(name.substr(0, name.find(':')));
          }
        }
      }
      return features;
    };
    const auto one_chamfer = [&](const TopoDS_Face& a, const TopoDS_Face& b) {
      const std::vector<std::string> fa = chamfer_features(a);
      const std::vector<std::string> fb = chamfer_features(b);
      return std::any_of(fa.begin(), fa.end(),
                         [&fb](const std::string& f) { return std::find(fb.begin(), fb.end(), f) != fb.end(); });
    };
    std::vector<int> apart;
    for (const int i : changed) {
      const TopoDS_Face& face = result.face(i);
      const Canonical::Face& analytic = modification->faces.Find(face);
      for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
        const int index = faces_of.FindIndex(edges.Current());
        if (index == 0) {
          continue;
        }
        for (const TopoDS_Shape& other : faces_of(index)) {
          const TopoDS_Face& beside = TopoDS::Face(other);
          if (other.IsSame(face) || of_input(beside)) {
            continue;
          }
          const Canonical::Face* converted = modification->faces.Seek(beside);
          occ::handle<Geom_Surface> surface;
          double within = analytic.exact;
          if (converted != nullptr) {
            surface = converted_global(beside, *converted);
            within = std::max(within, converted->exact);
          } else if (elementary(beside)) {
            surface = global_surface(beside);
          }
          if (surface.IsNull() || surface->DynamicType() != analytic.surface->DynamicType() ||
              (!one_chamfer(face, beside) && !contact_changes(TopoDS::Edge(edges.Current()), face, beside)) ||
              !lies_on(face, surface, within)) {
            continue;
          }
          apart.push_back(i);
          const int at_index = result.face_index(beside);
          if (converted != nullptr && at_index >= 0) {
            apart.push_back(at_index);
          }
          if (trace) {
            std::fprintf(stderr, "dressup-trace: walked face %s left: a piece apart from %s on one surface\n",
                         names_of(face).c_str(), names_of(beside).c_str());
          }
        }
      }
    }
    if (!apart.empty()) {
      std::vector<int> kept;
      wider = false;
      for (const int i : changed) {
        if (std::find(apart.begin(), apart.end(), i) != apart.end()) {
          modification->faces.UnBind(result.face(i));
          continue;
        }
        kept.push_back(i);
        wider = wider || modification->faces.Find(result.face(i)).exact > kExact;
      }
      changed = kept;
      if (!wider) {
        return nullptr;
      }
    }
    // A changed face onto the surface of a face beside it of the same kind
    // where its own lies on that within its tolerance: an unchanged face's
    // first (the kernel's exact surface: its analytic piece of a rim beside
    // the walked one), else a changed one's converted before it (the pieces
    // of a closed rim walked apart). Each piece fitted on its own lies a
    // little off the others, and the join of faces on one surface takes
    // only surfaces within 1e-6 of each other (face_join.hpp).
    std::vector<char> settled(static_cast<std::size_t>(result.face_count()), 0);
    for (const int i : changed) {
      const TopoDS_Face& face = result.face(i);
      Canonical::Face& analytic = modification->faces.ChangeFind(face);
      if (analytic.exact > kExact) {
        TopLoc_Location location;
        occ::handle<Geom_Surface> own = BRep_Tool::Surface(face, location);
        if (!own.IsNull() && own->IsKind(STANDARD_TYPE(Geom_RectangularTrimmedSurface))) {
          own = occ::down_cast<Geom_RectangularTrimmedSurface>(own)->BasisSurface();
        }
        bool snapped = false;
        std::string onto;
        for (int pass = 0; pass < 2 && !snapped && !own.IsNull(); ++pass) {
          for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More() && !snapped; edges.Next()) {
            const int index = faces_of.FindIndex(edges.Current());
            if (index == 0) {
              continue;
            }
            for (const TopoDS_Shape& other : faces_of(index)) {
              if (other.IsSame(face)) {
                continue;
              }
              const TopoDS_Face& beside = TopoDS::Face(other);
              const Canonical::Face* converted = modification->faces.Seek(beside);
              const int at_index = result.face_index(beside);
              const bool earlier = at_index >= 0 && settled[static_cast<std::size_t>(at_index)] != 0;
              occ::handle<Geom_Surface> surface;
              if (pass == 0 && converted == nullptr && elementary(beside) && !of_input(beside)) {
                surface = global_surface(beside);
              } else if (pass == 1 && converted != nullptr && earlier) {
                TopLoc_Location at;
                BRep_Tool::Surface(beside, at);
                surface = converted->surface;
                if (!at.IsIdentity()) {
                  surface = occ::down_cast<Geom_Surface>(surface->Transformed(at.Transformation()));
                }
              }
              if (surface.IsNull() || surface->DynamicType() != analytic.surface->DynamicType() ||
                  !lies_on(face, surface, analytic.exact)) {
                continue;
              }
              // In the face's local frame (a copy: placing it may turn it).
              occ::handle<Geom_Surface> local = occ::down_cast<Geom_Surface>(surface->Copy());
              if (!location.IsIdentity()) {
                local = occ::down_cast<Geom_Surface>(local->Transformed(location.Transformation().Inverted()));
              }
              // (A ring keeps the surface's seam along its own.)
              TopoDS_Edge seam;
              std::optional<Canonical::Face> on =
                  analytic.ring && seams_of(face, seam) == 1 ? ring_placed(face, seam, own, local, analytic.exact)
                                                             : placed(face, own, local, analytic.exact, true);
              if (on && on->ring == analytic.ring) {
                on->exact = analytic.exact;
                analytic = *on;
                snapped = true;
                onto = names_of(beside);
                break;
              }
            }
          }
        }
        if (trace) {
          std::fprintf(stderr, "dressup-trace: walked face %s taken as a %s within %g%s%s%s\n", names_of(face).c_str(),
                       analytic.surface->DynamicType()->Name(), analytic.exact,
                       analytic.ring ? ", a ring on its seam" : "", onto.empty() ? "" : ", on the surface of ",
                       onto.c_str());
        }
      }
      settled[static_cast<std::size_t>(i)] = 1;
    }
    std::string refused;
    ShapePtr out = modified(result, modification, changed, kExact, trace ? &refused : nullptr);
    if (trace && !out) {
      std::fprintf(stderr,
                   "dressup-trace: walked faces left as they were: the converted body did not check valid (%s)\n",
                   refused.c_str());
    } else if (trace) {
      // (The volume before and after, for a conversion that turned a face
      // inside out or cut a ring the wrong way round.)
      GProp_GProps before;
      GProp_GProps after;
      BRepGProp::VolumeProperties(result.occt(), before);
      BRepGProp::VolumeProperties(out->occt(), after);
      std::fprintf(stderr, "dressup-trace: walked faces converted: volume %.6f before, %.6f after\n", before.Mass(),
                   after.Mass());
    }
    return out;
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
      on->exact = exact;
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

namespace {

// (mitcad#4392) Faces on a spindle torus put on the surface of revolution
// of its meridian circle about its axis, of the same parameters: the
// surfaces, and the pcurves as they are.
class SpindleRevolutions : public BRepTools_Modification {
public:
  ShapeData<occ::handle<Geom_Surface>> faces; // in the face's local frame

  bool NewSurface(const TopoDS_Face& F, occ::handle<Geom_Surface>& S, TopLoc_Location& L, double& Tol,
                  bool& RevWires, bool& RevFace) override {
    const occ::handle<Geom_Surface>* surface = faces.Seek(F);
    if (surface == nullptr) {
      return false;
    }
    BRep_Tool::Surface(F, L);
    S = *surface;
    Tol = BRep_Tool::Tolerance(F);
    RevWires = false;
    RevFace = false;
    return true;
  }

  bool NewCurve(const TopoDS_Edge&, occ::handle<Geom_Curve>&, TopLoc_Location&, double&) override { return false; }

  bool NewPoint(const TopoDS_Vertex&, gp_Pnt&, double&) override { return false; }

  bool NewCurve2d(const TopoDS_Edge& E, const TopoDS_Face& F, const TopoDS_Edge&, const TopoDS_Face&,
                  occ::handle<Geom2d_Curve>& C, double& Tol) override {
    if (faces.Seek(F) == nullptr) {
      return false;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> old = BRep_Tool::CurveOnSurface(E, F, first, last);
    if (old.IsNull()) {
      return false;
    }
    C = occ::down_cast<Geom2d_Curve>(old->Copy());
    Tol = BRep_Tool::Tolerance(E);
    return !C.IsNull();
  }

  bool NewParameter(const TopoDS_Vertex&, const TopoDS_Edge&, double&, double&) override { return false; }

  GeomAbs_Shape Continuity(const TopoDS_Edge& E, const TopoDS_Face& F1, const TopoDS_Face& F2, const TopoDS_Edge&,
                           const TopoDS_Face&, const TopoDS_Face&) override {
    return BRep_Tool::Continuity(E, F1, F2);
  }
};

// The surface of revolution of the same points at the same parameters as
// the spindle torus `face` lies on (in the face's local frame); none for
// any other face, and for a face closed on a seam.
occ::handle<Geom_Surface> spindle_revolution(const TopoDS_Face& face) {
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    if (BRep_Tool::IsClosed(TopoDS::Edge(edges.Current()), face)) {
      return nullptr;
    }
  }
  TopLoc_Location location;
  const occ::handle<Geom_ToroidalSurface> torus =
      occ::down_cast<Geom_ToroidalSurface>(BRep_Tool::Surface(face, location));
  if (torus.IsNull() || torus->MinorRadius() <= torus->MajorRadius()) {
    return nullptr;
  }
  // The torus' point at (u, v) is O + (R + r cos v)(cos u X + sin u Y) +
  // r sin v D (its frame's x, y and direction): the meridian circle in the
  // plane of X and D about O + R X, from X towards D, turned by u about
  // the axis X ^ Y (which takes X to Y, whether the frame is direct or not).
  const gp_Ax3 frame = torus->Position();
  const gp_Dir x = frame.XDirection();
  const gp_Dir d = frame.Direction();
  const gp_Pnt centre = frame.Location().Translated(gp_Vec(x) * torus->MajorRadius());
  const occ::handle<Geom_Circle> meridian = new Geom_Circle(gp_Ax2(centre, x ^ d, x), torus->MinorRadius());
  const occ::handle<Geom_Surface> revolution =
      new Geom_SurfaceOfRevolution(meridian, gp_Ax1(frame.Location(), x ^ frame.YDirection()));
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  constexpr int kGrid = 6;
  for (int i = 0; i <= kGrid; ++i) {
    for (int j = 0; j <= kGrid; ++j) {
      const double u = u0 + (u1 - u0) * i / kGrid;
      const double v = v0 + (v1 - v0) * j / kGrid;
      if (torus->Value(u, v).Distance(revolution->Value(u, v)) > Precision::Confusion()) {
        return nullptr;
      }
    }
  }
  return revolution;
}

} // namespace

ShapePtr spindle_revolutions(const Shape& shape) {
  try {
    OCC_CATCH_SIGNALS
    const occ::handle<SpindleRevolutions> modification = new SpindleRevolutions();
    std::vector<int> changed;
    for (int i = 0; i < shape.face_count(); ++i) {
      if (const occ::handle<Geom_Surface> revolution = spindle_revolution(shape.face(i))) {
        modification->faces.Bind(shape.face(i), revolution);
        changed.push_back(i);
      }
    }
    if (changed.empty()) {
      return nullptr;
    }
    BRepTools_Modifier modifier(shape.occt(), modification);
    if (!modifier.IsDone()) {
      return nullptr;
    }
    for (const int i : changed) {
      if (!BRepCheck_Analyzer(modifier.ModifiedShape(shape.face(i))).IsValid()) {
        return nullptr;
      }
    }
    std::vector<Shape::NamedFace> named;
    named.reserve(static_cast<std::size_t>(shape.face_count()));
    for (int i = 0; i < shape.face_count(); ++i) {
      named.push_back({modifier.ModifiedShape(shape.face(i)), shape.face_names(i)});
    }
    auto out = std::make_shared<Shape>(modifier.ModifiedShape(shape.occt()), named);
    if (out->face_count() != shape.face_count()) {
      return nullptr;
    }
    out->set_unified(shape.unified());
    out->copy_notes(shape);
    return out;
  } catch (const Standard_Failure&) {
    return nullptr;
  }
}

} // namespace mitcad::geometry::detail
