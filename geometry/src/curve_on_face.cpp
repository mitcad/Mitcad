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
#include <Geom_Surface.hxx>
#include <GeomAbs_Shape.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_HArray1.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_State.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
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

// The 3D curve of a curve in the surface's parameters, within
// kApproximation of the surface.
ModelCurve curve_on_surface(const Piece& piece, const occ::handle<Geom2d_BSplineCurve>& uv, int spans,
                            GeomAbs_Shape continuity = GeomAbs_C1) {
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
  return edge_curve(edge);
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
    // A held end's point on the face, within the import's geometric
    // tolerance (mitcad#224).
    const auto check_on_face = [&](const CurveOnFaceEnd& held, double gap, const gp_Pnt& point, bool at_start) {
      if (held.hold == Hold::Free || gap <= kOnFace) {
        return;
      }
      throw std::invalid_argument(placed_error(
          said_at(at_start,
                  "the curve's start is held at a point off the face: the face cannot hold it there; pick a curve, "
                  "an edge or a point that meets the face",
                  "the curve's end is held at a point off the face: the face cannot hold it there; pick a curve, "
                  "an edge or a point that meets the face"),
          std::string("the held ") + (at_start ? "start" : "end") + " is " + number_text(gap) + " mm from face " +
              face,
          {face_place(face), point_place(point)}));
    };
    check_on_face(start, places.gaps.front(), points.front(), true);
    check_on_face(end, places.gaps.back(), points.back(), false);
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
