// SPDX-License-Identifier: MIT
#include "mitcad/geometry/curve_on_face.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <limits>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepExtrema_SupportType.hxx>
#include <BRepLib.hxx>
#include <BRepTools.hxx>
#include <BSplCLib.hxx>
#include <BRep_Tool.hxx>
#include <Geom2dAPI_InterCurveCurve.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <Geom2dInt_GInter.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <IntRes2d_IntersectionPoint.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomConvert.hxx>
#include <GeomConvert_CompCurveToBSplineCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BoundedCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <GeomAbs_Shape.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_IndexedMap.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopAbs_State.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "mitcad/geometry/user_error.hpp"
#include "spine.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// How near the face a source curve must lie (mm): the import's geometric
// tolerance (mitcad#224).
constexpr double kOnFace = 1e-2;
// The accuracy of the 3D curve built on the surface (mm).
constexpr double kApproximation = 1e-7;
// Points closer than this (mm) are one place.
constexpr double kSamePlace = 1e-7;
// The tolerance of the classification of a curve's samples in the face's
// parameters (as iso_curve.cpp's).
constexpr double kClassify = 1e-7;
// A tangent turning more than this (radians, half a degree) where two
// source curves meet is a corner.
constexpr double kCorner = 0.5 * 3.14159265358979323846 / 180.0;
// The largest turn (radians, five degrees) between two places of the arc
// that an offset's corner is rounded with.
constexpr double kArcStep = 5.0 * 3.14159265358979323846 / 180.0;
// Samples of the fitted curve per span between two points it passes.
constexpr int kSamplesPerSpan = 24;
// The places along a source curve an offset starts from: at least this
// many, and one at least every kSpacing of its length.
constexpr int kLeastPlaces = 64;
constexpr double kSpacing = 0.5;
constexpr int kMostPlaces = 2000;
// The steps of an offset's walk over the surface: at least this many, and
// none longer than kStep (mm).
constexpr int kLeastSteps = 16;
constexpr double kStep = 0.05;
constexpr int kMostSteps = 4000;

// One piece of a face with its surface and its range of parameters.
struct Piece {
  TopoDS_Face face;
  occ::handle<Geom_Surface> surface;
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
};

Piece piece_of(const TopoDS_Face& face) {
  Piece piece;
  piece.face = face;
  piece.surface = BRep_Tool::Surface(face);
  if (piece.surface.IsNull()) {
    throw std::runtime_error("the face has no surface");
  }
  BRepTools::UVBounds(face, piece.u0, piece.u1, piece.v0, piece.v1);
  return piece;
}

// The distance from a point to a face and where the face's nearest point
// lies in its surface's parameters.
struct Nearest {
  double distance = std::numeric_limits<double>::infinity();
  gp_Pnt2d uv;
};

Nearest nearest_on(const Piece& piece, const gp_Pnt& point) {
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), piece.face);
  Nearest found;
  if (!distance.IsDone() || distance.NbSolution() < 1) {
    return found;
  }
  found.distance = distance.Value();
  if (distance.SupportTypeShape2(1) == BRepExtrema_IsInFace) {
    double u = 0.0;
    double v = 0.0;
    distance.ParOnFaceS2(1, u, v);
    found.uv = gp_Pnt2d(u, v);
  } else {
    // On an edge or a vertex of the face: its parameters on the surface.
    ShapeAnalysis_Surface analysis(piece.surface);
    found.uv = analysis.ValueOfUV(distance.PointOnShape2(1), kClassify);
  }
  return found;
}

// The pieces a face name finds.
std::vector<Piece> pieces_of(const Shape& shape, const std::string& face) {
  const std::vector<int> found = shape.find_faces(face);
  if (found.empty()) {
    throw std::invalid_argument(no_face_error(face));
  }
  std::vector<Piece> pieces;
  for (const int f : found) {
    pieces.push_back(piece_of(shape.face(f)));
  }
  return pieces;
}

// The piece nearest to a point.
Piece nearest_piece(const std::vector<Piece>& pieces, const gp_Pnt& point) {
  std::size_t best = 0;
  double nearest = std::numeric_limits<double>::infinity();
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    const double d = nearest_on(pieces[i], point).distance;
    if (d < nearest) {
      nearest = d;
      best = i;
    }
  }
  return pieces[best];
}

// `value` moved by whole periods to lie nearest `near` (a periodic
// parameter made continuous along a curve).
double nearest_turn(double value, double near, bool periodic, double period) {
  if (!periodic || !(period > 0.0)) {
    return value;
  }
  return value - period * std::round((value - near) / period);
}

// `uv` made continuous with `before` across a periodic surface's seams.
gp_Pnt2d continued(const Piece& piece, const gp_Pnt2d& uv, const gp_Pnt2d& before) {
  const Geom_Surface& s = *piece.surface;
  return gp_Pnt2d(nearest_turn(uv.X(), before.X(), s.IsUPeriodic(), s.IsUPeriodic() ? s.UPeriod() : 0.0),
                  nearest_turn(uv.Y(), before.Y(), s.IsVPeriodic(), s.IsVPeriodic() ? s.VPeriod() : 0.0));
}

// `value` moved by whole periods into [low, high] where it can be.
double into_range(double value, double low, double high, bool periodic, double period) {
  if (!periodic || !(period > 0.0)) {
    return value;
  }
  while (value < low - kClassify) {
    value += period;
  }
  while (value > high + kClassify && value - period >= low - kClassify) {
    value -= period;
  }
  return value;
}

// Whether the point of the surface's parameters lies on the face (inside
// it or on its boundary), a periodic parameter taken round into the
// face's range.
bool on_face(const Piece& piece, const gp_Pnt2d& uv) {
  const Geom_Surface& s = *piece.surface;
  const gp_Pnt2d at(
      into_range(uv.X(), piece.u0, piece.u1, s.IsUPeriodic(), s.IsUPeriodic() ? s.UPeriod() : 0.0),
      into_range(uv.Y(), piece.v0, piece.v1, s.IsVPeriodic(), s.IsVPeriodic() ? s.VPeriod() : 0.0));
  BRepClass_FaceClassifier classifier(piece.face, at, kClassify);
  const TopAbs_State state = classifier.State();
  return state == TopAbs_IN || state == TopAbs_ON;
}

// The spline in the surface's parameters through `uv` at `params`.
occ::handle<Geom2d_BSplineCurve> spline_through(const std::vector<gp_Pnt2d>& uv, const std::vector<double>& params) {
  const int n = static_cast<int>(uv.size());
  occ::handle<NCollection_HArray1<gp_Pnt2d>> points = new NCollection_HArray1<gp_Pnt2d>(1, n);
  occ::handle<NCollection_HArray1<double>> at = new NCollection_HArray1<double>(1, n);
  for (int i = 0; i < n; ++i) {
    points->SetValue(i + 1, uv[static_cast<std::size_t>(i)]);
    at->SetValue(i + 1, params[static_cast<std::size_t>(i)]);
  }
  Geom2dAPI_Interpolate interpolate(points, at, false, 1.0e-12);
  interpolate.Perform();
  if (!interpolate.IsDone()) {
    throw std::runtime_error("the curve through the points could not be fitted on the face");
  }
  return interpolate.Curve();
}

// Parameters spaced by the distances of the points in space (chord
// length), from 0.
std::vector<double> chord_parameters(const std::vector<gp_Pnt>& points) {
  std::vector<double> params{0.0};
  for (std::size_t i = 1; i < points.size(); ++i) {
    params.push_back(params.back() + points[i].Distance(points[i - 1]));
  }
  return params;
}

// The edge of a curve in the surface's parameters with its 3D curve, within
// kApproximation of the surface.
TopoDS_Edge edge_on_surface(const Piece& piece, const occ::handle<Geom2d_BSplineCurve>& uv, int spans,
                            GeomAbs_Shape continuity) {
  BRepBuilderAPI_MakeEdge make(occ::handle<Geom2d_Curve>(uv), piece.surface, uv->FirstParameter(),
                               uv->LastParameter());
  if (!make.IsDone()) {
    throw std::runtime_error("the curve could not be laid onto the face");
  }
  TopoDS_Edge edge = make.Edge();
  const int segments = std::clamp(spans * 4, 32, 4000);
  if (!BRepLib::BuildCurve3d(edge, kApproximation, continuity, 14, segments)) {
    throw std::runtime_error("the curve could not be laid onto the face");
  }
  return edge;
}

// The 3D curve of a curve in the surface's parameters, within
// kApproximation of the surface.
ModelCurve curve_on_surface(const Piece& piece, const occ::handle<Geom2d_BSplineCurve>& uv, int spans,
                            GeomAbs_Shape continuity = GeomAbs_C1) {
  return edge_curve(edge_on_surface(piece, uv, spans, continuity));
}

// Whether the curve in the surface's parameters stays on the face from
// `first` to `last` of its parameters, sampled `samples` times between.
bool stays_on_face(const Piece& piece, const occ::handle<Geom2d_BSplineCurve>& uv, double first, double last,
                   int samples) {
  for (int i = 1; i < samples; ++i) {
    const double t = first + (last - first) * i / samples;
    if (!on_face(piece, uv->Value(t))) {
      return false;
    }
  }
  return true;
}

// The unit normal out of the face (the surface's normal, the other way on
// a reversed face) and the surface's first derivatives at `uv`.
struct SurfaceFrame {
  gp_Pnt point;
  gp_Vec du;
  gp_Vec dv;
  gp_Vec normal;
};

SurfaceFrame surface_frame(const Piece& piece, const gp_Pnt2d& uv) {
  SurfaceFrame f;
  piece.surface->D1(uv.X(), uv.Y(), f.point, f.du, f.dv);
  f.normal = f.du.Crossed(f.dv);
  const double length = f.normal.Magnitude();
  if (!(length > 1e-12)) {
    throw std::invalid_argument("the face's surface has no direction across it at a place of the offset (an apex "
                                "or a collapsed edge): the offset cannot be measured along it there");
  }
  f.normal /= length;
  if (piece.face.Orientation() == TopAbs_REVERSED) {
    f.normal.Reverse();
  }
  return f;
}

// `w` turned into the tangent plane of the frame, of unit length.
gp_Vec tangential(const SurfaceFrame& f, const gp_Vec& w) {
  gp_Vec t = w - f.normal * w.Dot(f.normal);
  const double length = t.Magnitude();
  if (!(length > 1e-12)) {
    throw std::invalid_argument("the offset's way along the face stands square to the face: the face turns too "
                                "sharply for the distance");
  }
  return t / length;
}

// How fast the surface's parameters change per millimetre along the
// tangent direction `w` at the frame.
gp_Vec2d parameter_speed(const SurfaceFrame& f, const gp_Vec& w) {
  const double e = f.du.Dot(f.du);
  const double g = f.dv.Dot(f.dv);
  const double ff = f.du.Dot(f.dv);
  const double a = f.du.Dot(w);
  const double b = f.dv.Dot(w);
  const double det = e * g - ff * ff;
  if (!(det > 1e-24)) {
    throw std::invalid_argument("the face's surface has no direction across it at a place of the offset (an apex "
                                "or a collapsed edge): the offset cannot be measured along it there");
  }
  return gp_Vec2d((a * g - b * ff) / det, (b * e - a * ff) / det);
}

// The place reached from `uv` going `length` mm over the surface, starting
// along the tangent direction `w`: short steps (the midpoint rule), the
// direction carried from step to step in the surface's tangent planes, a
// geodesic within the steps' accuracy.
gp_Pnt2d walked(const Piece& piece, gp_Pnt2d uv, gp_Vec w, double length) {
  const int steps = std::clamp(static_cast<int>(std::ceil(length / kStep)), kLeastSteps, kMostSteps);
  const double h = length / steps;
  for (int i = 0; i < steps; ++i) {
    const SurfaceFrame start = surface_frame(piece, uv);
    w = tangential(start, w);
    const gp_Vec2d half = parameter_speed(start, w) * (0.5 * h);
    const gp_Pnt2d middle(uv.X() + half.X(), uv.Y() + half.Y());
    const SurfaceFrame mid = surface_frame(piece, middle);
    const gp_Vec wm = tangential(mid, w);
    const gp_Vec2d whole = parameter_speed(mid, wm) * h;
    const gp_Pnt2d next(uv.X() + whole.X(), uv.Y() + whole.Y());
    const gp_Pnt end = piece.surface->Value(next.X(), next.Y());
    const gp_Vec moved(start.point, end);
    // The way on: the step's own direction, carried into the next tangent
    // plane (the start's where the step was too short to tell).
    if (moved.Magnitude() > 1e-12) {
      w = moved;
    }
    uv = next;
  }
  return uv;
}

std::string number_text(double value) {
  char text[32];
  std::snprintf(text, sizeof(text), "%.6g", value);
  return text;
}

} // namespace

namespace {

// The fit points of a curve on a face, each at the face's nearest point,
// the parameters continuous: in the surface's parameters, on the surface,
// and how far each point was from the face.
struct FitPlaces {
  std::vector<gp_Pnt2d> uv;
  std::vector<gp_Pnt> on;
  std::vector<double> gaps;
};

FitPlaces fit_places(const Piece& piece, const std::string& face, const std::vector<gp_Pnt>& points) {
  FitPlaces out;
  for (const gp_Pnt& point : points) {
    const Nearest found = nearest_on(piece, point);
    if (!std::isfinite(found.distance)) {
      throw std::runtime_error("the face's point nearest to a point of the curve could not be found");
    }
    const gp_Pnt2d at = out.uv.empty() ? found.uv : continued(piece, found.uv, out.uv.back());
    const gp_Pnt place = piece.surface->Value(at.X(), at.Y());
    if (!out.on.empty() && place.Distance(out.on.back()) <= kSamePlace) {
      throw std::invalid_argument(face_error(
          face, "two points of the curve, one after the other, come to the same place on the face: pick each "
                "point once",
          "two points of the curve on face " + face + " come to the same place on it"));
    }
    out.uv.push_back(at);
    out.on.push_back(place);
    out.gaps.push_back(found.distance);
  }
  return out;
}

// Refuses a fitted curve that leaves the face between two of its points.
void check_spans(const Piece& piece, const std::string& face, const occ::handle<Geom2d_BSplineCurve>& spline,
                 const std::vector<double>& params) {
  for (std::size_t i = 0; i + 1 < params.size(); ++i) {
    if (!stays_on_face(piece, spline, params[i], params[i + 1], kSamplesPerSpan)) {
      throw std::invalid_argument(face_error(
          face, "the curve leaves the face between its points: it would cross a hole or the face's boundary; move "
                "or add points so that it stays on the face",
          "the curve on face " + face + " leaves the face between points " + std::to_string(i + 1) + " and " +
              std::to_string(i + 2)));
    }
  }
}

// The derivatives a held end gives the curve in the surface's parameters
// (mitcad#4145): none (order 0), the first (order 1, Tangent) or the first
// and the second (order 2, Curvature).
struct EndDerivatives {
  int order = 0;
  gp_Vec2d d1;
  gp_Vec2d d2;
};

// The change of the surface's parameters that moves along `w` (a vector in
// the tangent plane): Su a + Sv b = w, solved by the first fundamental
// form; none where the surface has no direction across it.
std::optional<gp_Vec2d> in_parameters(const gp_Vec& su, const gp_Vec& sv, const gp_Vec& w) {
  const double e = su.Dot(su);
  const double g = sv.Dot(sv);
  const double f = su.Dot(sv);
  const double det = e * g - f * f;
  if (!(det > 1e-12 * e * g) || !(e > 0.0) || !(g > 0.0)) {
    return std::nullopt;
  }
  const double a = su.Dot(w);
  const double b = sv.Dot(w);
  return gp_Vec2d((a * g - b * f) / det, (b * e - a * f) / det);
}

// One whole message for each end, so that each is translated whole.
const char* said_at(bool start, const char* at_start, const char* at_end) { return start ? at_start : at_end; }

// The derivatives of a held end at `uv` of the surface: the end's
// direction carried into the tangent plane, of unit length (the curve's
// parameter is spaced by length), and for Curvature the second derivative
// whose part across the direction in the tangent plane is the curvature
// vector's there (the part along the face's normal is then the face's own
// bend in that direction, as on any curve lying on it). Refused in words
// where the direction stands square to the face (within half a degree) or
// the surface has no direction across it.
EndDerivatives end_derivatives(const Piece& piece, const std::string& face, const gp_Pnt2d& uv,
                               const CurveOnFaceEnd& end, bool start) {
  EndDerivatives out;
  if (end.hold != CurveOnFaceEnd::Hold::Tangent && end.hold != CurveOnFaceEnd::Hold::Curvature) {
    return out;
  }
  gp_Pnt p;
  gp_Vec su;
  gp_Vec sv;
  gp_Vec suu;
  gp_Vec svv;
  gp_Vec suv;
  piece.surface->D2(uv.X(), uv.Y(), p, su, sv, suu, svv, suv);
  const auto no_direction = [&] {
    return std::invalid_argument(placed_error(
        said_at(start,
                "the face has no direction across it where the curve's start is held (an apex or a collapsed "
                "edge): the face cannot hold the curve's direction there",
                "the face has no direction across it where the curve's end is held (an apex or a collapsed "
                "edge): the face cannot hold the curve's direction there"),
        std::string("the surface of face ") + face + " is degenerate at the held " + (start ? "start" : "end"),
        {face_place(face), point_place(p)}));
  };
  gp_Vec normal = su.Crossed(sv);
  const double across = normal.Magnitude();
  if (!(across > 1e-12)) {
    throw no_direction();
  }
  normal /= across;
  const double length = end.tangent.Magnitude();
  if (!(length > 1e-12)) {
    throw std::invalid_argument(placed_error(
        said_at(start, "the curve's start is held tangent, but the curve it meets has no direction there",
                "the curve's end is held tangent, but the curve it meets has no direction there"),
        std::string("the held ") + (start ? "start" : "end") + "'s direction has no length",
        {face_place(face), point_place(p)}));
  }
  gp_Vec w = end.tangent / length;
  w -= normal * w.Dot(normal);
  if (!(w.Magnitude() > std::sin(kCorner))) {
    throw std::invalid_argument(placed_error(
        said_at(start,
                "the direction the curve's start takes stands square to the face: the face cannot hold the curve "
                "in that direction; pick a curve that meets the face at a slant or along it",
                "the direction the curve's end takes stands square to the face: the face cannot hold the curve "
                "in that direction; pick a curve that meets the face at a slant or along it"),
        std::string("the held ") + (start ? "start" : "end") + "'s direction is within half a degree of the normal "
                                                              "of face " +
            face,
        {face_place(face), point_place(p)}));
  }
  w.Normalize();
  const std::optional<gp_Vec2d> d1 = in_parameters(su, sv, w);
  if (!d1) {
    throw no_direction();
  }
  out.order = 1;
  out.d1 = *d1;
  if (end.hold != CurveOnFaceEnd::Hold::Curvature) {
    return out;
  }
  // The curvature vector's part in the tangent plane across the direction.
  gp_Vec k = end.curvature - normal * end.curvature.Dot(normal);
  k -= w * k.Dot(w);
  // c'' = Su u'' + Sv v'' + q, q the surface's own bend along the way.
  const double a = d1->X();
  const double b = d1->Y();
  const gp_Vec q = suu * (a * a) + suv * (2.0 * a * b) + svv * (b * b);
  const std::optional<gp_Vec2d> d2 = in_parameters(su, sv, k - (q - normal * q.Dot(normal)));
  if (!d2) {
    throw no_direction();
  }
  out.order = 2;
  out.d2 = *d2;
  return out;
}

// The spline in the surface's parameters through `uv` at `params` with the
// ends' derivatives (mitcad#4145): a cubic (lower for too few conditions)
// whose knots are the averages of the conditions' parameters, solved by
// OCCT's interpolation with orders of contact; at the start the point
// comes first, at the end last, so that the banded system keeps its
// diagonal.
occ::handle<Geom2d_BSplineCurve> spline_with_ends(const std::vector<gp_Pnt2d>& uv, const std::vector<double>& params,
                                                  const EndDerivatives& start, const EndDerivatives& end) {
  struct Row {
    double t = 0.0;
    int order = 0;
    gp_Pnt2d value;
  };
  std::vector<Row> rows;
  rows.push_back({params.front(), 0, uv.front()});
  if (start.order >= 1) {
    rows.push_back({params.front(), 1, gp_Pnt2d(start.d1.XY())});
  }
  if (start.order >= 2) {
    rows.push_back({params.front(), 2, gp_Pnt2d(start.d2.XY())});
  }
  for (std::size_t i = 1; i + 1 < uv.size(); ++i) {
    rows.push_back({params[i], 0, uv[i]});
  }
  if (end.order >= 2) {
    rows.push_back({params.back(), 2, gp_Pnt2d(end.d2.XY())});
  }
  if (end.order >= 1) {
    rows.push_back({params.back(), 1, gp_Pnt2d(end.d1.XY())});
  }
  rows.push_back({params.back(), 0, uv.back()});
  const int m = static_cast<int>(rows.size());
  const int degree = std::min(3, m - 1);
  NCollection_Array1<double> flat(1, m + degree + 1);
  for (int i = 1; i <= degree + 1; ++i) {
    flat.SetValue(i, params.front());
    flat.SetValue(m + i, params.back());
  }
  for (int j = 1; j <= m - degree - 1; ++j) {
    double sum = 0.0;
    for (int i = j; i < j + degree; ++i) {
      sum += rows[static_cast<std::size_t>(i)].t;
    }
    flat.SetValue(degree + 1 + j, sum / degree);
  }
  NCollection_Array1<double> at(1, m);
  NCollection_Array1<int> contact(1, m);
  NCollection_Array1<gp_Pnt2d> poles(1, m);
  for (int i = 0; i < m; ++i) {
    const Row& row = rows[static_cast<std::size_t>(i)];
    at.SetValue(i + 1, row.t);
    contact.SetValue(i + 1, row.order);
    poles.SetValue(i + 1, row.value);
  }
  int inversion = 0;
  BSplCLib::Interpolate(degree, flat, at, contact, poles, inversion);
  if (inversion != 0) {
    throw std::runtime_error("the curve through the points could not be fitted on the face with its ends held");
  }
  const int count = BSplCLib::KnotsLength(flat);
  NCollection_Array1<double> knots(1, count);
  NCollection_Array1<int> mults(1, count);
  BSplCLib::Knots(flat, knots, mults);
  return new Geom2d_BSplineCurve(poles, knots, mults, degree);
}

// Refuses a held end's point off the face: it must lie on it within the
// import's geometric tolerance (mitcad#224). `gap` how far it is.
void check_held_on_face(const std::string& face, const CurveOnFaceEnd& held, double gap, const gp_Pnt& point,
                        bool at_start) {
  if (held.hold == CurveOnFaceEnd::Hold::Free || gap <= kOnFace) {
    return;
  }
  throw std::invalid_argument(placed_error(
      said_at(at_start,
              "the curve's start is held at a point off the face: the face cannot hold it there; pick a curve, "
              "an edge or a point that meets the face",
              "the curve's end is held at a point off the face: the face cannot hold it there; pick a curve, "
              "an edge or a point that meets the face"),
      std::string("the held ") + (at_start ? "start" : "end") + " is " + number_text(gap) + " mm from face " + face,
      {face_place(face), point_place(point)}));
}

} // namespace

ModelCurve curve_on_face(const Shape& shape, const std::string& face, const std::vector<gp_Pnt>& points) {
  if (points.size() < 2) {
    throw std::invalid_argument("a curve on a face needs at least two points on the face");
  }
  return detail::run("curve on face", [&] {
    const std::vector<Piece> pieces = pieces_of(shape, face);
    const Piece piece = nearest_piece(pieces, points.front());
    // Each point at the face's nearest point, the parameters continuous.
    const FitPlaces places = fit_places(piece, face, points);
    const std::vector<double> params = chord_parameters(places.on);
    const occ::handle<Geom2d_BSplineCurve> spline = spline_through(places.uv, params);
    check_spans(piece, face, spline, params);
    return curve_on_surface(piece, spline, static_cast<int>(points.size()));
  });
}

ModelCurve curve_on_face(const Shape& shape, const std::string& face, const std::vector<gp_Pnt>& points,
                         const CurveOnFaceEnd& start, const CurveOnFaceEnd& end) {
  using Hold = CurveOnFaceEnd::Hold;
  if (start.hold == Hold::Free && end.hold == Hold::Free) {
    return curve_on_face(shape, face, points);
  }
  if (points.size() < 2) {
    throw std::invalid_argument("a curve on a face needs at least two points on the face");
  }
  return detail::run("curve on face", [&] {
    const std::vector<Piece> pieces = pieces_of(shape, face);
    const Piece piece = nearest_piece(pieces, points.front());
    const FitPlaces places = fit_places(piece, face, points);
    check_held_on_face(face, start, places.gaps.front(), points.front(), true);
    check_held_on_face(face, end, places.gaps.back(), points.back(), false);
    const std::vector<double> params = chord_parameters(places.on);
    const EndDerivatives first = end_derivatives(piece, face, places.uv.front(), start, true);
    const EndDerivatives last = end_derivatives(piece, face, places.uv.back(), end, false);
    // Points only: the fit of the free curve, through the held places.
    const occ::handle<Geom2d_BSplineCurve> spline = first.order == 0 && last.order == 0
                                                        ? spline_through(places.uv, params)
                                                        : spline_with_ends(places.uv, params, first, last);
    check_spans(piece, face, spline, params);
    const bool curvature = start.hold == Hold::Curvature || end.hold == Hold::Curvature;
    return curve_on_surface(piece, spline, static_cast<int>(points.size()), curvature ? GeomAbs_C2 : GeomAbs_C1);
  });
}

// Curves across several faces (mitcad#4640) ------------------------------

namespace {

// Distances of a point to two faces within this (mm) are a tie.
constexpr double kTie = 1e-6;

// A piece of a chosen face, the index of the name that found it and its
// edges, each once.
struct ChosenPiece {
  std::size_t name = 0;
  Piece piece;
  std::vector<TopoDS_Edge> edges;
};

std::vector<ChosenPiece> chosen_pieces(const Shape& shape, const std::vector<std::string>& faces) {
  std::vector<ChosenPiece> out;
  for (std::size_t n = 0; n < faces.size(); ++n) {
    for (const Piece& piece : pieces_of(shape, faces[n])) {
      ChosenPiece chosen;
      chosen.name = n;
      chosen.piece = piece;
      NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
      TopExp::MapShapes(piece.face, TopAbs_EDGE, edges);
      for (int i = 1; i <= edges.Extent(); ++i) {
        const TopoDS_Edge& edge = TopoDS::Edge(edges.FindKey(i));
        if (!BRep_Tool::Degenerated(edge)) {
          chosen.edges.push_back(edge);
        }
      }
      out.push_back(std::move(chosen));
    }
  }
  return out;
}

// The edges two pieces share.
std::vector<TopoDS_Edge> shared_edges(const ChosenPiece& a, const ChosenPiece& b) {
  std::vector<TopoDS_Edge> out;
  for (const TopoDS_Edge& edge : a.edges) {
    const auto same = [&edge](const TopoDS_Edge& other) { return other.IsSame(edge); };
    if (std::any_of(b.edges.begin(), b.edges.end(), same)) {
      out.push_back(edge);
    }
  }
  return out;
}

// Refuses chosen faces that are not joined into one through the edges
// they share; the faces apart from the first one's group are painted.
void check_faces_meet(const std::vector<std::string>& faces, const std::vector<ChosenPiece>& pieces) {
  const std::size_t n = faces.size();
  std::vector<std::vector<bool>> meet(n, std::vector<bool>(n, false));
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    for (std::size_t j = i + 1; j < pieces.size(); ++j) {
      const std::size_t a = pieces[i].name;
      const std::size_t b = pieces[j].name;
      if (a != b && !meet[a][b] && !shared_edges(pieces[i], pieces[j]).empty()) {
        meet[a][b] = true;
        meet[b][a] = true;
      }
    }
  }
  std::vector<bool> reached(n, false);
  reached[0] = true;
  std::vector<std::size_t> todo{0};
  while (!todo.empty()) {
    const std::size_t a = todo.back();
    todo.pop_back();
    for (std::size_t b = 0; b < n; ++b) {
      if (meet[a][b] && !reached[b]) {
        reached[b] = true;
        todo.push_back(b);
      }
    }
  }
  std::vector<ErrorPlace> places;
  std::string apart;
  for (std::size_t b = 0; b < n; ++b) {
    if (!reached[b]) {
      places.push_back(face_place(faces[b]));
      apart += (apart.empty() ? "" : ", ") + faces[b];
    }
  }
  if (places.empty()) {
    return;
  }
  throw std::invalid_argument(placed_error(
      "the faces of a curve on faces must meet at edges: pick faces that join one another, each sharing an edge "
      "with another of them",
      "face(s) " + apart + " share no edge with face " + faces[0] + " or the chosen faces joined to it", places));
}

// The unit normal out of the face at `uv`; none where the surface has no
// direction across it.
std::optional<gp_Vec> outward_normal(const Piece& piece, const gp_Pnt2d& uv) {
  gp_Pnt p;
  gp_Vec du;
  gp_Vec dv;
  piece.surface->D1(uv.X(), uv.Y(), p, du, dv);
  gp_Vec normal = du.Crossed(dv);
  const double length = normal.Magnitude();
  if (!(length > 1e-12)) {
    return std::nullopt;
  }
  normal /= length;
  if (piece.face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  return normal;
}

// `v` carried from the face whose normal is `from` over the edge running
// along `e` (unit) onto the face whose normal is `to`, as the faces would be
// unfolded about the edge: its part along the edge kept, its part across
// the edge in the first face's tangent plane turned into the second's, its
// part along the normal onto the second's normal. Faces that meet smoothly
// (one normal) leave it as it is.
gp_Vec carried_over(const gp_Vec& v, const gp_Vec& e, const gp_Vec& from, const gp_Vec& to) {
  gp_Vec a = from - e * from.Dot(e);
  gp_Vec b = to - e * to.Dot(e);
  if (!(a.Magnitude() > 1e-12) || !(b.Magnitude() > 1e-12)) {
    return v;
  }
  a.Normalize();
  b.Normalize();
  const gp_Vec across_a = e.Crossed(a);
  const gp_Vec across_b = e.Crossed(b);
  return e * v.Dot(e) + across_b * v.Dot(across_a) + b * v.Dot(a);
}

// `v` laid into the tangent plane of normal `n`.
gp_Vec in_plane(const gp_Vec& v, const gp_Vec& n) { return v - n * v.Dot(n); }

// Where the curve crosses from one run's face to the next one's: the place
// on the edge they share, how the curve is held there on each of the two
// faces, and whether a fit point is the crossing itself (the run before's
// last, the run after's first).
struct Crossing {
  gp_Pnt at;
  CurveOnFaceEnd before;
  CurveOnFaceEnd after;
  bool last_point = false;
  bool first_point = false;
};

// The crossing between the runs on `a` (ending with the fit place `p`, at
// `t0` of the provisional spline `fit`) and on `b` (starting with `q` at
// `t1`).
Crossing crossing_between(const ChosenPiece& a, const ChosenPiece& b, const std::vector<std::string>& faces,
                          const occ::handle<Geom_BSplineCurve>& fit, double t0, double t1, const gp_Pnt& p,
                          const gp_Pnt& q) {
  const std::string& face_a = faces[a.name];
  const std::string& face_b = faces[b.name];
  const std::vector<TopoDS_Edge> edges = shared_edges(a, b);
  if (edges.empty()) {
    throw std::invalid_argument(placed_error(
        "two points of the curve, one after the other, lie on faces that do not meet at an edge: add a point on "
        "each face the curve crosses between them",
        "consecutive points of the curve lie on faces " + face_a + " and " + face_b + ", which share no edge",
        {face_place(face_a), face_place(face_b), point_place(p), point_place(q)}));
  }
  const TopoDS_Edge segment = BRepBuilderAPI_MakeEdge(occ::handle<Geom_Curve>(fit), t0, t1).Edge();
  double best = std::numeric_limits<double>::infinity();
  Crossing out;
  TopoDS_Edge on;
  double t = t0;
  double along = 0.0;
  for (const TopoDS_Edge& edge : edges) {
    BRepExtrema_DistShapeShape distance(segment, edge);
    if (!distance.IsDone() || distance.NbSolution() < 1 || !(distance.Value() < best)) {
      continue;
    }
    best = distance.Value();
    on = edge;
    out.at = distance.PointOnShape2(1);
    if (distance.SupportTypeShape1(1) == BRepExtrema_IsOnEdge) {
      distance.ParOnEdgeS1(1, t);
    } else {
      const gp_Pnt there = distance.PointOnShape1(1);
      t = there.Distance(fit->Value(t0)) <= there.Distance(fit->Value(t1)) ? t0 : t1;
    }
    if (distance.SupportTypeShape2(1) == BRepExtrema_IsOnEdge) {
      distance.ParOnEdgeS2(1, along);
    } else {
      along = BRep_Tool::Parameter(TopoDS::Vertex(distance.SupportOnShape2(1)), edge);
    }
  }
  if (on.IsNull()) {
    throw std::runtime_error("where the curve crosses from one face to the next could not be found");
  }
  // A fit point within the import's geometric tolerance (mitcad#224) of
  // the crossing is the crossing: the curve runs through the edge's point
  // there, which lies on both faces.
  out.last_point = p.Distance(out.at) <= kOnFace;
  out.first_point = q.Distance(out.at) <= kOnFace;
  // The edge's direction and the faces' normals there.
  gp_Pnt where;
  gp_Vec e;
  BRepAdaptor_Curve(on).D1(along, where, e);
  const std::optional<gp_Vec> na = outward_normal(a.piece, nearest_on(a.piece, out.at).uv);
  const std::optional<gp_Vec> nb = outward_normal(b.piece, nearest_on(b.piece, out.at).uv);
  if (!(e.Magnitude() > 1e-12) || !na || !nb) {
    throw std::invalid_argument(placed_error(
        "the faces have no direction across them where the curve crosses from one to the next (an apex or a "
        "collapsed edge): move the points so that the curve crosses elsewhere",
        "the surface of face " + face_a + " or " + face_b + ", or their edge, is degenerate at the crossing",
        {face_place(face_a), face_place(face_b), point_place(out.at)}));
  }
  e.Normalize();
  // The provisional spline's direction and curvature vector there, as the
  // first face sees them and as the second face sees them carried back
  // over the edge, averaged: one way across the edge on both faces.
  gp_Pnt point;
  gp_Vec d1;
  gp_Vec d2;
  fit->D2(t, point, d1, d2);
  const double speed = d1.Magnitude();
  if (!(speed > 1e-12)) {
    throw std::runtime_error("the provisional curve through the points has no direction where it crosses an edge");
  }
  const gp_Vec dir = d1 / speed;
  const gp_Vec bend = (d2 - dir * d2.Dot(dir)) / (speed * speed);
  gp_Vec tangent = in_plane(dir, *na) + carried_over(in_plane(dir, *nb), e, *nb, *na);
  if (!(tangent.Magnitude() > std::sin(kCorner))) {
    throw std::invalid_argument(placed_error(
        "where the curve crosses from one face to the next it would run square to the faces: move or add points "
        "near the edge between them",
        "the curve crosses from face " + face_a + " to face " + face_b + " square to both",
        {face_place(face_a), face_place(face_b), point_place(out.at)}));
  }
  tangent.Normalize();
  const gp_Vec curvature = (in_plane(bend, *na) + carried_over(in_plane(bend, *nb), e, *nb, *na)) * 0.5;
  out.before.hold = CurveOnFaceEnd::Hold::Curvature;
  out.before.tangent = tangent;
  out.before.curvature = curvature;
  out.after.hold = CurveOnFaceEnd::Hold::Curvature;
  out.after.tangent = carried_over(tangent, e, *na, *nb);
  out.after.curvature = carried_over(curvature, e, *na, *nb);
  return out;
}

// The spline through `on` at `params` (chord-length), the provisional
// curve that tells where the curve crosses each edge.
occ::handle<Geom_BSplineCurve> provisional_fit(const std::vector<gp_Pnt>& on, const std::vector<double>& params) {
  const int n = static_cast<int>(on.size());
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, n);
  occ::handle<NCollection_HArray1<double>> at = new NCollection_HArray1<double>(1, n);
  for (int i = 0; i < n; ++i) {
    points->SetValue(i + 1, on[static_cast<std::size_t>(i)]);
    at->SetValue(i + 1, params[static_cast<std::size_t>(i)]);
  }
  GeomAPI_Interpolate interpolate(points, at, false, kSamePlace);
  interpolate.Perform();
  if (!interpolate.IsDone()) {
    throw std::runtime_error("the curve through the points could not be fitted across the faces");
  }
  return interpolate.Curve();
}

// The B-spline of an edge's 3D curve over the edge's range.
occ::handle<Geom_BSplineCurve> edge_spline(const TopoDS_Edge& edge) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  if (curve.IsNull()) {
    throw std::runtime_error("the curve could not be laid onto the face");
  }
  const occ::handle<Geom_Curve> trimmed = new Geom_TrimmedCurve(curve, first, last);
  return GeomConvert::CurveToBSplineCurve(trimmed);
}

} // namespace

ModelCurve curve_on_faces(const Shape& shape, const std::vector<std::string>& faces,
                          const std::vector<gp_Pnt>& points, const CurveOnFaceEnd& start, const CurveOnFaceEnd& end) {
  if (faces.empty()) {
    throw std::invalid_argument("a curve on faces needs a face");
  }
  if (faces.size() == 1) {
    return curve_on_face(shape, faces.front(), points, start, end);
  }
  if (points.size() < 2) {
    throw std::invalid_argument("a curve on a face needs at least two points on the face");
  }
  return detail::run("curve on faces", [&] {
    const std::vector<ChosenPiece> pieces = chosen_pieces(shape, faces);
    check_faces_meet(faces, pieces);
    // Each point on the chosen face nearest to it; on a tie the face of
    // the point before.
    std::vector<std::size_t> owners;
    std::vector<gp_Pnt> on;
    for (std::size_t i = 0; i < points.size(); ++i) {
      std::vector<Nearest> to_each;
      double best = std::numeric_limits<double>::infinity();
      for (const ChosenPiece& chosen : pieces) {
        to_each.push_back(nearest_on(chosen.piece, points[i]));
        best = std::min(best, to_each.back().distance);
      }
      if (!std::isfinite(best)) {
        throw std::runtime_error("the face's point nearest to a point of the curve could not be found");
      }
      std::size_t owner = 0;
      if (!owners.empty() && to_each[owners.back()].distance <= best + kTie) {
        owner = owners.back();
      } else {
        while (to_each[owner].distance > best) {
          ++owner;
        }
      }
      const Piece& piece = pieces[owner].piece;
      const std::string& face = faces[pieces[owner].name];
      if (i == 0) {
        check_held_on_face(face, start, to_each[owner].distance, points[i], true);
      }
      if (i + 1 == points.size()) {
        check_held_on_face(face, end, to_each[owner].distance, points[i], false);
      }
      const gp_Pnt place = piece.surface->Value(to_each[owner].uv.X(), to_each[owner].uv.Y());
      if (!on.empty() && place.Distance(on.back()) <= kSamePlace) {
        throw std::invalid_argument(face_error(
            face, "two points of the curve, one after the other, come to the same place on the face: pick each "
                  "point once",
            "two points of the curve on face " + face + " come to the same place on it"));
      }
      owners.push_back(owner);
      on.push_back(place);
    }
    // The runs of points on one face.
    struct Run {
      std::size_t piece = 0;
      std::size_t first = 0;
      std::size_t last = 0;
    };
    std::vector<Run> runs;
    for (std::size_t i = 0; i < owners.size(); ++i) {
      if (runs.empty() || runs.back().piece != owners[i]) {
        runs.push_back({owners[i], i, i});
      } else {
        runs.back().last = i;
      }
    }
    // Where the curve crosses each edge between two runs.
    std::vector<Crossing> crossings;
    if (runs.size() > 1) {
      const std::vector<double> params = chord_parameters(on);
      const occ::handle<Geom_BSplineCurve> fit = provisional_fit(on, params);
      for (std::size_t r = 0; r + 1 < runs.size(); ++r) {
        const std::size_t i = runs[r].last;
        crossings.push_back(crossing_between(pieces[runs[r].piece], pieces[runs[r + 1].piece], faces, fit,
                                             params[i], params[i + 1], on[i], on[i + 1]));
      }
    }
    // Each run fitted on its face, held at its crossings, then joined.
    const bool curvature = runs.size() > 1 || start.hold == CurveOnFaceEnd::Hold::Curvature ||
                           end.hold == CurveOnFaceEnd::Hold::Curvature;
    std::vector<occ::handle<Geom_BSplineCurve>> splines;
    for (std::size_t r = 0; r < runs.size(); ++r) {
      const ChosenPiece& chosen = pieces[runs[r].piece];
      const std::string& face = faces[chosen.name];
      const bool after_crossing = r > 0;
      const bool before_crossing = r + 1 < runs.size();
      std::vector<gp_Pnt> places;
      if (after_crossing) {
        places.push_back(crossings[r - 1].at);
      }
      for (std::size_t i = runs[r].first; i <= runs[r].last; ++i) {
        // A point that is the crossing gives way to it; the curve's own
        // ends stay.
        const bool own_end = i == 0 || i + 1 == on.size();
        const bool taken = !own_end && ((after_crossing && i == runs[r].first && crossings[r - 1].first_point) ||
                                        (before_crossing && i == runs[r].last && crossings[r].last_point));
        if (!taken) {
          places.push_back(on[i]);
        }
      }
      if (before_crossing) {
        places.push_back(crossings[r].at);
      }
      const FitPlaces fitted = fit_places(chosen.piece, face, places);
      const std::vector<double> params = chord_parameters(fitted.on);
      const CurveOnFaceEnd& held_start = after_crossing ? crossings[r - 1].after : start;
      const CurveOnFaceEnd& held_end = before_crossing ? crossings[r].before : end;
      const EndDerivatives first = end_derivatives(chosen.piece, face, fitted.uv.front(), held_start, true);
      const EndDerivatives last = end_derivatives(chosen.piece, face, fitted.uv.back(), held_end, false);
      const occ::handle<Geom2d_BSplineCurve> spline = first.order == 0 && last.order == 0
                                                          ? spline_through(fitted.uv, params)
                                                          : spline_with_ends(fitted.uv, params, first, last);
      check_spans(chosen.piece, face, spline, params);
      const TopoDS_Edge edge = edge_on_surface(chosen.piece, spline, static_cast<int>(places.size()),
                                               curvature ? GeomAbs_C2 : GeomAbs_C1);
      splines.push_back(edge_spline(edge));
    }
    // One curve: each piece starting exactly where the one before ends
    // (both lie within kApproximation of the crossing), joined.
    GeomConvert_CompCurveToBSplineCurve joined(occ::handle<Geom_BoundedCurve>(splines.front()));
    for (std::size_t k = 1; k < splines.size(); ++k) {
      splines[k]->SetPole(1, splines[k - 1]->EndPoint());
      if (!joined.Add(occ::handle<Geom_BoundedCurve>(splines[k]), kApproximation, true, true, 0)) {
        throw std::runtime_error("the pieces of the curve on the faces could not be joined into one curve");
      }
    }
    return edge_curve(BRepBuilderAPI_MakeEdge(occ::handle<Geom_Curve>(joined.BSplineCurve())).Edge());
  });
}

namespace {

// What an offset reports, in words for the person and with the face's name
// for the agents.
struct OffsetWords {
  const std::string& face;
  double distance = 0.0;

  [[noreturn]] void off_face(const char* where) const {
    throw std::invalid_argument(face_error(
        face, "the offset runs off the face: the face cannot hold the curve at that distance on that side",
        "the offset " + number_text(distance) + " mm along face " + face + " runs off the face" + where));
  }
  [[noreturn]] void folds(const char* how) const {
    throw std::invalid_argument(face_error(
        face, "the offset folds over itself: the source bends more tightly than the distance on that side",
        "the offset " + number_text(distance) + " mm along face " + face + " " + how));
  }
  [[noreturn]] void off_source(double gap) const {
    throw std::invalid_argument(face_error(
        face, "the offset curve's source does not lie on the face: pick a curve or an edge on it",
        "the offset curve's source does not lie on the face: it is " + number_text(gap) + " mm from face " +
            face));
  }
  [[noreturn]] void corner_apart() const {
    throw std::invalid_argument(face_error(
        face, "the offset's sides meet nowhere at a corner of the source: its parts there are too short for the "
              "distance",
        "the offset " + number_text(distance) + " mm along face " + face +
            ": its sides meet nowhere at a corner of its source"));
  }
};

// One smooth run of the source offset: the run's offset in the surface's
// parameters over [first, last] of its parameters, and where the run ends
// on the source (its place in the surface's parameters and its unit
// tangent there).
struct RunOffset {
  occ::handle<Geom2d_BSplineCurve> spline;
  double first = 0.0;
  double last = 0.0;
  int places = 0;
  gp_Pnt2d source_start;
  gp_Pnt2d source_end;
  gp_Vec tangent_start;
  gp_Vec tangent_end;
  gp_Pnt2d offset_start;
  gp_Pnt2d offset_end;
};

// The offset of one smooth run of the source. `before` (the source's place
// where the run before ended) and `reached_before` (that run's last offset
// place) keep the surface's parameters continuous across the runs.
RunOffset offset_run(const Piece& piece, ShapeAnalysis_Surface& analysis, const Path& run, double distance,
                     const std::optional<gp_Pnt2d>& before_run, const std::optional<gp_Pnt2d>& reached_before,
                     const OffsetWords& words) {
  const detail::Spine spine(detail::path_wire(run));
  const double length = spine.length();
  if (!(length > kSamePlace)) {
    throw std::invalid_argument("a part of the offset curve's source has no length");
  }
  RunOffset out;
  out.places = std::clamp(static_cast<int>(std::ceil(length / kSpacing)), kLeastPlaces, kMostPlaces);
  std::vector<gp_Pnt2d> reached;
  std::vector<gp_Pnt> points;
  std::optional<gp_Pnt2d> before = before_run;
  for (int i = 0; i <= out.places; ++i) {
    const double s = length * i / out.places;
    const gp_Pnt p = spine.point(s);
    const gp_Pnt2d projected =
        before ? analysis.NextValueOfUV(*before, p, kClassify) : analysis.ValueOfUV(p, kClassify);
    const double gap = analysis.Gap();
    if (!(gap <= kOnFace) || (!before && !on_face(piece, projected))) {
      words.off_source(gap);
    }
    const gp_Pnt2d start = before ? continued(piece, projected, *before) : projected;
    const SurfaceFrame f = surface_frame(piece, start);
    const gp_Vec tangent = tangential(f, gp_Vec(spine.tangent(s)));
    // Left of the source seen from outside the face: normal × tangent.
    const gp_Vec side = f.normal.Crossed(tangent) * (distance > 0.0 ? 1.0 : -1.0);
    gp_Pnt2d end = walked(piece, start, side, std::abs(distance));
    if (!reached.empty()) {
      end = continued(piece, end, reached.back());
    } else if (reached_before) {
      end = continued(piece, end, *reached_before);
    }
    if (!on_face(piece, end)) {
      words.off_face("");
    }
    const gp_Pnt place = piece.surface->Value(end.X(), end.Y());
    if (!points.empty()) {
      const gp_Vec step(points.back(), place);
      if (step.Magnitude() <= kSamePlace) {
        words.folds("folds over itself");
      }
      // Going back against the source: folded over.
      if (step.Dot(tangent) < 0.0) {
        words.folds("runs back on itself");
      }
    }
    if (i == 0) {
      out.source_start = start;
      out.tangent_start = tangent;
    }
    out.source_end = start;
    out.tangent_end = tangent;
    reached.push_back(end);
    points.push_back(place);
    before = start;
  }
  const std::vector<double> params = chord_parameters(points);
  out.spline = spline_through(reached, params);
  out.first = params.front();
  out.last = params.back();
  out.offset_start = reached.front();
  out.offset_end = reached.back();
  return out;
}

// The corner's own offset between two runs that turn away from the
// offset's side: from the corner, the distance along the face in each
// direction between the first run's side at its end and the second's at
// its start, fitted by a spline in the surface's parameters; none where
// the runs meet without turning.
occ::handle<Geom2d_BSplineCurve> corner_arc(const Piece& piece, const gp_Pnt2d& corner, const gp_Vec& side_before,
                                            const gp_Vec& side_after, const gp_Pnt2d& reached_before,
                                            double distance, const OffsetWords& words) {
  const SurfaceFrame f = surface_frame(piece, corner);
  const gp_Vec a = tangential(f, side_before);
  const gp_Vec b = tangential(f, side_after);
  const double angle = a.AngleWithRef(b, f.normal);
  const int steps = std::max(4, static_cast<int>(std::ceil(std::abs(angle) / kArcStep)));
  std::vector<gp_Pnt2d> reached;
  std::vector<gp_Pnt> points;
  for (int k = 0; k <= steps; ++k) {
    const gp_Vec way = a.Rotated(gp_Ax1(f.point, gp_Dir(f.normal)), angle * k / steps);
    gp_Pnt2d end = walked(piece, corner, way, std::abs(distance));
    end = continued(piece, end, reached.empty() ? reached_before : reached.back());
    if (!on_face(piece, end)) {
      words.off_face(" round a corner of its source");
    }
    reached.push_back(end);
    points.push_back(piece.surface->Value(end.X(), end.Y()));
  }
  return spline_through(reached, chord_parameters(points));
}

// The spline over [first, last] of its parameters, a copy.
occ::handle<Geom2d_BSplineCurve> segment_of(const occ::handle<Geom2d_BSplineCurve>& spline, double first,
                                            double last) {
  occ::handle<Geom2d_BSplineCurve> part = occ::down_cast<Geom2d_BSplineCurve>(spline->Copy());
  if (first > part->FirstParameter() + 1e-12 || last < part->LastParameter() - 1e-12) {
    part->Segment(first, last);
  }
  return part;
}

// Where two runs' offsets cross near the corner between them: the
// parameters on each, the first run's as near its end and the second's as
// near its start as can be; none where they do not cross. The second run
// is taken round by whole periods of the surface to follow on from the
// first (where a closed source closes on a periodic face).
std::optional<std::pair<double, double>> crossing(const Piece& piece, const RunOffset& a, const RunOffset& b) {
  occ::handle<Geom2d_BSplineCurve> second = b.spline;
  const gp_Pnt2d shifted = continued(piece, b.offset_start, a.offset_end);
  const gp_Vec2d shift(b.offset_start, shifted);
  if (shift.Magnitude() > 1e-12) {
    second = occ::down_cast<Geom2d_BSplineCurve>(b.spline->Copy());
    second->Translate(shift);
  }
  const Geom2dAPI_InterCurveCurve inter(occ::handle<Geom2d_Curve>(a.spline), occ::handle<Geom2d_Curve>(second),
                                        1e-9);
  std::optional<std::pair<double, double>> best;
  double nearest = std::numeric_limits<double>::infinity();
  const double span_a = a.last - a.first;
  const double span_b = b.last - b.first;
  for (int i = 1; i <= inter.NbPoints(); ++i) {
    const IntRes2d_IntersectionPoint& point = inter.Intersector().Point(i);
    const double ua = point.ParamOnFirst();
    const double ub = point.ParamOnSecond();
    if (!(ua > a.first + 1e-9 && ub < b.last - 1e-9)) {
      continue;
    }
    const double away = (a.last - ua) / span_a + (ub - b.first) / span_b;
    if (away < nearest) {
      nearest = away;
      best = std::make_pair(ua, ub);
    }
  }
  return best;
}

} // namespace

std::vector<ModelCurve> offset_curve_on_face(const Shape& shape, const std::string& face, const Path& source,
                                             double distance) {
  if (source.empty()) {
    throw std::invalid_argument("an offset curve needs a curve to offset");
  }
  if (!std::isfinite(distance) || std::abs(distance) <= kSamePlace) {
    throw std::invalid_argument("an offset curve needs a distance");
  }
  return detail::run("offset curve", [&] {
    const OffsetWords words{face, distance};
    const std::vector<Piece> pieces = pieces_of(shape, face);
    const detail::Spine spine(detail::path_wire(source));
    if (!(spine.length() > kSamePlace)) {
      throw std::invalid_argument("the offset curve's source has no length");
    }
    const bool closed = spine.closed();
    // Each curve's tangents at its ends, and where the source turns at a
    // corner: after curve i (the last one: where a closed source closes).
    const std::size_t n = source.size();
    std::vector<gp_Vec> starts;
    std::vector<gp_Vec> ends;
    for (const PathCurve& curve : source) {
      const detail::Spine one(detail::path_wire(Path{curve}));
      starts.emplace_back(one.tangent(0.0));
      ends.emplace_back(one.tangent(one.length()));
    }
    std::vector<bool> corner_after(n, false);
    for (std::size_t i = 0; i < n; ++i) {
      if (i + 1 < n || closed) {
        corner_after[i] = ends[i].Angle(starts[(i + 1) % n]) > kCorner;
      }
    }
    // A closed source with corners starts at one, so that its runs end at
    // corners.
    std::size_t first_curve = 0;
    if (closed && !corner_after[n - 1]) {
      for (std::size_t i = 0; i + 1 < n; ++i) {
        if (corner_after[i]) {
          first_curve = i + 1;
          break;
        }
      }
    }
    std::vector<Path> runs;
    for (std::size_t k = 0; k < n; ++k) {
      const std::size_t i = (first_curve + k) % n;
      if (runs.empty()) {
        runs.emplace_back();
      }
      runs.back().push_back(source[i]);
      if (corner_after[i] && k + 1 < n) {
        runs.emplace_back();
      }
    }
    const bool closes_at_corner = closed && corner_after[(first_curve + n - 1) % n];
    const Piece piece = nearest_piece(pieces, detail::Spine(detail::path_wire(runs.front())).point(0.0));
    ShapeAnalysis_Surface analysis(piece.surface);
    std::vector<RunOffset> offsets;
    for (const Path& run : runs) {
      const std::optional<gp_Pnt2d> before =
          offsets.empty() ? std::nullopt : std::optional<gp_Pnt2d>(offsets.back().source_end);
      const std::optional<gp_Pnt2d> reached =
          offsets.empty() ? std::nullopt : std::optional<gp_Pnt2d>(offsets.back().offset_end);
      offsets.push_back(offset_run(piece, analysis, run, distance, before, reached, words));
    }
    // The corners: after run k (k + 1 < runs, or the closing one).
    const double sign = distance > 0.0 ? 1.0 : -1.0;
    std::vector<occ::handle<Geom2d_BSplineCurve>> arcs(offsets.size());
    const std::size_t corners = closes_at_corner ? offsets.size() : offsets.size() - 1;
    for (std::size_t k = 0; k < corners; ++k) {
      RunOffset& a = offsets[k];
      RunOffset& b = offsets[(k + 1) % offsets.size()];
      const SurfaceFrame f = surface_frame(piece, a.source_end);
      const gp_Vec side_before = f.normal.Crossed(a.tangent_end) * sign;
      const gp_Vec side_after = f.normal.Crossed(b.tangent_start) * sign;
      // The source turns towards the offset's side: the sides cross.
      const bool towards = a.tangent_end.Crossed(b.tangent_start).Dot(f.normal) * sign > 0.0;
      if (towards) {
        if (offsets.size() == 1) {
          // One run closing at a corner on itself: its ends cross.
          words.corner_apart();
        }
        const std::optional<std::pair<double, double>> at = crossing(piece, a, b);
        if (!at) {
          words.corner_apart();
        }
        a.last = at->first;
        b.first = at->second;
        if (!(a.last > a.first) || !(b.last > b.first)) {
          words.corner_apart();
        }
      } else {
        arcs[k] = corner_arc(piece, a.source_end, side_before, side_after, a.offset_end, distance, words);
      }
    }
    std::vector<ModelCurve> result;
    for (std::size_t k = 0; k < offsets.size(); ++k) {
      const RunOffset& run = offsets[k];
      const occ::handle<Geom2d_BSplineCurve> part = segment_of(run.spline, run.first, run.last);
      if (!stays_on_face(piece, part, part->FirstParameter(), part->LastParameter(), run.places * 4)) {
        words.off_face(" between its places");
      }
      result.push_back(curve_on_surface(piece, part, run.places));
      if (!arcs[k].IsNull()) {
        if (!stays_on_face(piece, arcs[k], arcs[k]->FirstParameter(), arcs[k]->LastParameter(), 64)) {
          words.off_face(" round a corner of its source");
        }
        result.push_back(curve_on_surface(piece, arcs[k], 8));
      }
    }
    return result;
  });
}

} // namespace mitcad::geometry
