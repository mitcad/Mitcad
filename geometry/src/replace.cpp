// SPDX-License-Identifier: MIT
#include "replace.hpp"

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <limits>
#include <map>
#include <memory>
#include <new>
#include <numeric>
#include <optional>
#include <set>
#include <stdexcept>
#include <utility>
#include <vector>

#include <BOPAlgo_Alerts.hxx>
#include <BOPAlgo_MakerVolume.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepLProp_SLProps.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAPI_IntCS.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomConvert.hxx>
#include <GeomLib.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BoundedCurve.hxx>
#include <Geom_BoundedSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_ElementarySurface.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <gp_Vec.hxx>

#include "face_join.hpp"
#include "face_select.hpp"
#include "history.hpp"
#include "shell_cavity.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

constexpr double kTwoPi = 6.28318530717958647692;
// A cell is inside or outside the body when no more than this share of
// its volume is on the other side.
constexpr double kMixed = 1.0e-4;
// replace_by_slab's whole cells (mitcad#3852): no more than this share of
// a cell's volume on the other side of the body's surface, what boolean
// operations leave where the cell's faces lie on the body's.
constexpr double kWholeCell = 1.0e-7;
// The least mean thickness (mm) of a cell whose volume the quick integration
// found to be nothing (mitcad#7003).
constexpr double kThinCell = 1.0e-5;
// A cell with a free-form face thinner in the mean than this share of its
// size is measured precisely whatever the quick integration gives it
// (quick_volume_uncertain, mitcad#7198).
constexpr double kUncertainCell = 5.0e-3;
// A boolean that found this many times the cell's volume in the part the cell
// has inside the body did not divide the body at the cell (mitcad#7198).
constexpr double kMisreadShare = 2.0;
// How far the volume of a body bounded by the cells' faces may be from the
// body's with the cells added and removed, as a share of the cells' volume.
constexpr double kBoundedVolume = 1.0e-2;

double diagonal(const Bnd_Box& box) { return box.IsVoid() ? 0.0 : std::sqrt(box.SquareExtent()); }

// True when sample points of the face lie on the other face's surface.
bool lies_on(const TopoDS_Face& face, const TopoDS_Face& other) {
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface surface(face, false);
  const occ::handle<Geom_Surface> target = BRep_Tool::Surface(other);
  for (const double s : {0.5, 0.3, 0.7}) {
    const gp_Pnt p = surface.Value(u0 + (u1 - u0) * s, v0 + (v1 - v0) * (1 - s));
    GeomAPI_ProjectPointOnSurf projection(p, target);
    if (projection.NbPoints() == 0 || projection.LowerDistance() > 1.0e-6) {
      return false;
    }
  }
  return true;
}

// A face on the whole surface (or the given part of it), with the original
// face's location.
std::optional<TopoDS_Face> face_on(const occ::handle<Geom_Surface>& surface, double u0, double u1,
                                   double v0, double v1, const TopLoc_Location& location) {
  BRepBuilderAPI_MakeFace maker(surface, u0, u1, v0, v1, Precision::Confusion());
  if (!maker.IsDone()) {
    return std::nullopt;
  }
  return TopoDS::Face(maker.Face().Moved(location));
}

// How far `extended` continues a surface towards where its straight lines
// come together (ruling_fold), as a share of the way there.
constexpr double kShortOfFold = 0.5;

// A surface that runs straight one way (a B-spline of degree 1 along u
// with `along_u`, else along v: a ruled surface such as a parting line's
// drafted surface) continued along its straight lines past its end at the
// parameter `at` (`forward`: towards larger parameters): the distance, along
// the lines, to where they come nearest together and the surface folds, its
// normal there less than half its size at the end and turning over past it.
// Rulings that lean in towards an axis meet there, and continued past it the
// surface runs back through itself (mitcad#5871: a parting line's drafted
// surface round a quarter of a round post, leaning in going down, folded
// where its rulings met on the post's axis, on the planes of the post's flat
// sides; the lines where those planes cut it ran into the fold, and the
// division of space left the wall's piece in no region at the target). Null
// where the surface does not run straight that way, or its lines spread or
// only twist past one another ahead.
std::optional<double> ruling_fold(const occ::handle<Geom_BSplineSurface>& surface, bool along_u, double at,
                                  bool forward) {
  if (surface.IsNull() || (along_u ? surface->UDegree() : surface->VDegree()) != 1) {
    return std::nullopt;
  }
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  surface->Bounds(u0, u1, v0, v1);
  const double from = along_u ? v0 : u0;
  const double to = along_u ? v1 : u1;
  const double sign = forward ? 1.0 : -1.0;
  constexpr int kSamples = 64;
  std::optional<double> nearest;
  for (int i = 0; i <= kSamples; ++i) {
    const double across_at = from + (to - from) * i / kSamples;
    gp_Pnt point;
    gp_Vec du;
    gp_Vec dv;
    gp_Vec duu;
    gp_Vec dvv;
    gp_Vec duv;
    surface->D2(along_u ? at : across_at, along_u ? across_at : at, point, du, dv, duu, dvv, duv);
    const gp_Vec& along = along_u ? du : dv;
    const gp_Vec& across = along_u ? dv : du;
    // Along a straight line the normal changes linearly with the parameter
    // (t from the end): normal + t change, smallest at `t` below.
    const gp_Vec normal = across.Crossed(along);
    const gp_Vec change = duv.Crossed(along);
    const double size = normal.SquareMagnitude();
    const double rate = change.SquareMagnitude();
    if (!(size > 0.0) || !(rate > 0.0)) {
      continue;
    }
    const double t = -sign * normal.Dot(change) / rate;
    if (!(t > 0.0)) {
      continue;
    }
    // A fold, not lines that twist past one another (a hyperboloid's
    // waist): the normal shrinks to less than half its size.
    const gp_Vec least = normal + change * (sign * t);
    if (least.SquareMagnitude() > 0.25 * size) {
      continue;
    }
    const double distance = t * along.Magnitude();
    nearest = nearest ? std::min(*nearest, distance) : distance;
  }
  return nearest;
}

// A curve that ends (not closed) continued `length` past each end with
// matching tangents, as a B-spline; null for a closed curve or where it
// cannot be continued.
occ::handle<Geom_Curve> continued_curve(const occ::handle<Geom_Curve>& curve, double length) {
  if (curve.IsNull() || curve->IsClosed() || curve->IsPeriodic() || Precision::IsInfinite(curve->FirstParameter()) ||
      Precision::IsInfinite(curve->LastParameter())) {
    return occ::handle<Geom_Curve>();
  }
  try {
    occ::handle<Geom_BoundedCurve> spline = GeomConvert::CurveToBSplineCurve(curve);
    if (spline.IsNull()) {
      return occ::handle<Geom_Curve>();
    }
    for (const bool after : {false, true}) {
      gp_Pnt end;
      gp_Vec tangent;
      spline->D1(after ? spline->LastParameter() : spline->FirstParameter(), end, tangent);
      if (tangent.Magnitude() < gp::Resolution()) {
        return occ::handle<Geom_Curve>();
      }
      tangent.Normalize();
      GeomLib::ExtendCurveToPoint(spline, end.Translated(tangent * (after ? length : -length)), 1, after);
    }
    return spline;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    return occ::handle<Geom_Curve>();
  }
}

// The face's surface continued past its edges until it crosses the box:
// a plane as a face covering the box, cylinders and cones along their axes
// (a cone up to its apex), spheres and tori whole, other surfaces to their
// natural bounds and, where those end, extrapolated `reach` further (a
// B-spline continues with matching tangents; one that runs straight that
// way only half the way to where its straight lines come together, as a
// cone up to its apex: ruling_fold). Directions in which the surface closes
// on itself stay as they are. The face itself when the surface cannot be
// continued. With `along_curve` (replace_by_slab's `along_curves`,
// mitcad#6385), a surface of linear extrusion whose curve ends (a pad's or
// a pocket's side on a piece of a sketch spline) is continued along the
// curve too, `reach` past each end with matching tangents; without it such
// a surface ends where its curve does.
TopoDS_Face extended(const TopoDS_Face& face, const Bnd_Box& around, bool along_curve = false) {
  if (const auto plane = face_plane(face)) {
    return plane_face(*plane, around);
  }
  const double reach = std::max(1.0, diagonal(around));
  const BRepAdaptor_Surface surface(face);
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  std::optional<TopoDS_Face> result;
  switch (surface.GetType()) {
  case GeomAbs_Cylinder:
    result =
        BRepBuilderAPI_MakeFace(surface.Cylinder(), 0.0, kTwoPi, v0 - reach, v1 + reach).Face();
    break;
  case GeomAbs_Cone: {
    const gp_Cone cone = surface.Cone();
    // Up to the apex, on the side of it the face lies on.
    const double apex = -cone.RefRadius() / std::sin(cone.SemiAngle());
    const double gap = 1.0e-6 * reach;
    const bool after = (v0 + v1) / 2.0 > apex;
    const double low = after ? std::max(apex + gap, v0 - reach) : v0 - reach;
    const double high = after ? v1 + reach : std::min(apex - gap, v1 + reach);
    result = BRepBuilderAPI_MakeFace(cone, 0.0, kTwoPi, low, high).Face();
    break;
  }
  case GeomAbs_Sphere:
    result = BRepBuilderAPI_MakeFace(surface.Sphere()).Face();
    break;
  case GeomAbs_Torus:
    result = BRepBuilderAPI_MakeFace(surface.Torus()).Face();
    break;
  default: {
    TopLoc_Location location;
    occ::handle<Geom_Surface> geometry = BRep_Tool::Surface(face, location);
    // A trimmed surface continues as its basis.
    while (const auto trimmed = occ::down_cast<Geom_RectangularTrimmedSurface>(geometry)) {
      geometry = trimmed->BasisSurface();
    }
    if (along_curve) {
      if (const auto extrusion = occ::down_cast<Geom_SurfaceOfLinearExtrusion>(geometry)) {
        if (const occ::handle<Geom_Curve> longer = continued_curve(extrusion->BasisCurve(), reach)) {
          geometry = new Geom_SurfaceOfLinearExtrusion(longer, extrusion->Direction());
        }
      }
    }
    double a0 = 0, a1 = 0, b0 = 0, b1 = 0;
    geometry->Bounds(a0, a1, b0, b1);
    if (geometry->IsKind(STANDARD_TYPE(Geom_BoundedSurface))) {
      // Extended on a copy: the body's surface stays as it is.
      occ::handle<Geom_BoundedSurface> bounded =
          occ::down_cast<Geom_BoundedSurface>(geometry->Copy());
      const bool u_closed = geometry->IsUClosed() || geometry->IsUPeriodic();
      const bool v_closed = geometry->IsVClosed() || geometry->IsVPeriodic();
      // How far each end is continued: `reach`, or where the surface runs
      // straight that way, half the way to where its straight lines come
      // together (mitcad#5871). Measured on the surface as it is: the
      // continuation raises its degree.
      const occ::handle<Geom_BSplineSurface> spline = occ::down_cast<Geom_BSplineSurface>(geometry);
      const auto length = [&](bool in_u, bool after) {
        if (spline.IsNull()) {
          return reach;
        }
        double s0 = 0, s1 = 0, t0 = 0, t1 = 0;
        spline->Bounds(s0, s1, t0, t1);
        const double at = in_u ? (after ? s1 : s0) : (after ? t1 : t0);
        const std::optional<double> fold = ruling_fold(spline, in_u, at, after);
        if (!fold) {
          return reach;
        }
        const double short_of = std::min(reach, kShortOfFold * *fold);
        detail::shell_trace(std::string("region: a surface's ") + (after ? "end" : "start") + " along " +
                            (in_u ? "u" : "v") + " continued " + std::to_string(short_of) +
                            " mm, its straight lines coming together " + std::to_string(*fold) + " mm past it");
        return short_of;
      };
      const double u_lengths[2] = {length(true, false), length(true, true)};
      const double v_lengths[2] = {length(false, false), length(false, true)};
      for (const bool after : {false, true}) {
        const double u_length = u_lengths[after ? 1 : 0];
        const double v_length = v_lengths[after ? 1 : 0];
        if (!u_closed && u_length > Precision::Confusion()) {
          GeomLib::ExtendSurfByLength(bounded, u_length, 1, true, after);
        }
        if (!v_closed && v_length > Precision::Confusion()) {
          GeomLib::ExtendSurfByLength(bounded, v_length, 1, false, after);
        }
      }
      geometry = bounded;
      geometry->Bounds(a0, a1, b0, b1);
    } else {
      // Surfaces of extrusion and revolution, offsets: infinite bounds
      // become the face's ones and `reach` more.
      a0 = Precision::IsInfinite(a0) ? u0 - reach : a0;
      a1 = Precision::IsInfinite(a1) ? u1 + reach : a1;
      b0 = Precision::IsInfinite(b0) ? v0 - reach : b0;
      b1 = Precision::IsInfinite(b1) ? v1 + reach : b1;
    }
    result = face_on(geometry, a0, a1, b0, b1, location);
    break;
  }
  }
  // The continued surface must hold the face (an extrapolation that does
  // not is of no use).
  if (!result || !lies_on(face, *result)) {
    return face;
  }
  return *result;
}

// A continued face that closes round its axis (a cylinder, cone, sphere or
// torus going once round), in parts with no seam: two halves round the
// axis, a torus's halves also split round its tube, all on the face's own
// surface (mitcad#4427: the division of space lost the moved place in the
// column the continued cone's seam ran through, beside a frustum's top,
// wherever the seam was turned; on a torus, the piece of a flat beside its
// seam). The halves part a quarter turn from the side of the axis towards
// the centre of `others`, at the face's own seam when that is on the axis.
// Each part lies on a copy of the surface of its own: where two parts meet
// a whole turn apart in the parameters (the first half's start and the
// second half's end), the edge the division makes common to both keeps one
// curve per surface, so on one shared surface it would have one of the two
// parts' parameters in both, and the other part's wire would not close
// (mitcad#4427: the half ring's piece on the torus, from u 7.85 to 1.57 in
// one wire; on the frustum, a whole column of space with no cell). The
// halves also part away from `keep_off`, the points where the other walls
// cross the edges of the replaced faces on this wall (wall_crossings): where
// a quarter turn lies within a degree of one of them, the halves part at the
// turn of the 32 nearest the quarter turn that lies farthest from them
// (mitcad#4427: the half ring's pad turned 45 degrees with its corner
// 0.00002 inside the flat's edge, its sides continued as chords of that edge
// ending 0.00002 from the quarter turns: there the parts' edge, the chord's
// plane, the flat and the ring met at one point, and the division left the
// flat's middle and the -X half with one cell on both sides, so dropped
// them). None for a face that does not close round.
std::vector<TopoDS_Face> without_seams(const TopoDS_Face& whole, const Bnd_Box& others,
                                       const std::vector<gp_Pnt>& keep_off) {
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(whole, location);
  const occ::handle<Geom_ElementarySurface> elementary = occ::down_cast<Geom_ElementarySurface>(surface);
  if (elementary.IsNull() || !surface->IsUPeriodic()) {
    return {};
  }
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(whole, u0, u1, v0, v1);
  const double period = surface->UPeriod();
  if (u1 - u0 < period * (1.0 - 1.0e-9)) {
    return {};
  }
  double start = u0;
  if (!others.IsVoid()) {
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    others.Get(x0, y0, z0, x1, y1, z1);
    // The centre in the surface's own frame (the face's location undone).
    const gp_Pnt centre = gp_Pnt(0.5 * (x0 + x1), 0.5 * (y0 + y1), 0.5 * (z0 + z1))
                              .Transformed(location.Transformation().Inverted());
    const gp_Ax3& position = elementary->Position();
    const gp_Vec to(position.Location(), centre);
    const double x = to.Dot(gp_Vec(position.XDirection()));
    const double y = to.Dot(gp_Vec(position.YDirection()));
    if (std::hypot(x, y) > 1.0e-9 * std::max(1.0, to.Magnitude())) {
      start = std::atan2(y, x) + 0.25 * period;
    }
  }
  // The angles of `keep_off` round the axis, in the surface's parameter.
  std::vector<double> angles;
  {
    const gp_Ax3& position = elementary->Position();
    for (const gp_Pnt& point : keep_off) {
      const gp_Vec to(position.Location(), point.Transformed(location.Transformation().Inverted()));
      const double x = to.Dot(gp_Vec(position.XDirection()));
      const double y = to.Dot(gp_Vec(position.YDirection()));
      if (std::hypot(x, y) > 1.0e-9 * std::max(1.0, to.Magnitude())) {
        angles.push_back(std::atan2(y, x));
      }
    }
  }
  // How far the nearer of the halves' two edges (half a turn apart) lies
  // from the nearest of them.
  const double half_turn = 0.5 * period;
  const auto clearance = [&](double at) {
    double nearest = 0.5 * half_turn;
    for (double angle : angles) {
      nearest = std::min(nearest, std::abs(std::remainder(angle - at, half_turn)));
    }
    return nearest;
  };
  if (clearance(start) < period / 360.0) {
    const double quarter = start;
    double best = clearance(start);
    for (int k = 1; k < 16; ++k) {
      for (const int side : {1, -1}) {
        const double at = quarter + side * k * period / 32.0;
        if (const double clear = clearance(at); clear > best + 1.0e-12) {
          best = clear;
          start = at;
        }
      }
    }
    detail::shell_trace("region: the halves part " + std::to_string((start - quarter) / period * 360.0) +
                        " degrees from the quarter turn, away from where the other walls cross the faces' edges");
  }
  std::vector<std::pair<double, double>> rounds{{v0, v1}};
  if (surface->IsVPeriodic() && v1 - v0 >= surface->VPeriod() * (1.0 - 1.0e-9)) {
    const double quarter = 0.25 * surface->VPeriod();
    rounds = {{v0 + quarter, v0 + 3.0 * quarter}, {v0 + 3.0 * quarter, v0 + 5.0 * quarter}};
  }
  std::vector<TopoDS_Face> parts;
  for (int half = 0; half < 2; ++half) {
    for (const auto& [va, vb] : rounds) {
      const occ::handle<Geom_Surface> own = occ::down_cast<Geom_Surface>(surface->Copy());
      if (own.IsNull()) {
        return {};
      }
      const std::optional<TopoDS_Face> made =
          face_on(own, start + 0.5 * half * period, start + 0.5 * (half + 1) * period, va, vb, location);
      if (!made) {
        return {};
      }
      parts.push_back(*made);
    }
  }
  return parts;
}

// The points the halves of wall `w` part away from (without_seams,
// mitcad#4427): the ends of the edges the replaced faces (`sources`) share
// with the neighbours on that wall, and where the other walls' surfaces
// (`others`) cross those edges. Each of these points is where the division
// meets three surfaces at once.
std::vector<gp_Pnt> wall_crossings(const Shape& body, const std::set<int>& sources, const std::vector<int>& neighbours,
                                   const std::vector<int>& wall_of, int w, const std::vector<TopoDS_Face>& others) {
  ShapeMap on_wall;
  for (std::size_t i = 0; i < neighbours.size(); ++i) {
    if (wall_of[i] == w) {
      TopExp::MapShapes(body.face(neighbours[i]), TopAbs_EDGE, on_wall);
    }
  }
  std::vector<gp_Pnt> points;
  ShapeMap seen;
  for (int f : sources) {
    for (TopExp_Explorer it(body.face(f), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (!on_wall.Contains(edge) || seen.Contains(edge) || BRep_Tool::Degenerated(edge)) {
        continue;
      }
      seen.Add(edge);
      TopoDS_Vertex a;
      TopoDS_Vertex b;
      TopExp::Vertices(edge, a, b);
      for (const TopoDS_Vertex& end : {a, b}) {
        if (!end.IsNull()) {
          points.push_back(BRep_Tool::Pnt(end));
        }
      }
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
      if (curve.IsNull() || !(last > first)) {
        continue;
      }
      const occ::handle<Geom_Curve> trimmed = new Geom_TrimmedCurve(curve, first, last);
      for (const TopoDS_Face& other : others) {
        const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(other);
        if (surface.IsNull()) {
          continue;
        }
        try {
          GeomAPI_IntCS crossing(trimmed, surface);
          if (!crossing.IsDone()) {
            continue;
          }
          for (int k = 1; k <= crossing.NbPoints(); ++k) {
            points.push_back(crossing.Point(k));
          }
        } catch (const Standard_Failure&) {
          // No crossings known for this pair: the halves part as before.
        }
      }
    }
  }
  return points;
}

// True for the surfaces whose faces the boolean operations' merge joins by
// their geometry; others only when they are the same surface.
bool elementary(const TopoDS_Face& face) {
  switch (BRepAdaptor_Surface(face, false).GetType()) {
  case GeomAbs_Plane:
  case GeomAbs_Cylinder:
  case GeomAbs_Cone:
  case GeomAbs_Sphere:
  case GeomAbs_Torus:
    return true;
  default:
    return false;
  }
}

// True when the two surfaces give the face's points at the same parameters.
bool same_parameters(const TopoDS_Face& face, const occ::handle<Geom_Surface>& a,
                     const occ::handle<Geom_Surface>& b) {
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  for (const double s : {0.0, 0.25, 0.5, 0.75, 1.0}) {
    for (const double t : {0.0, 0.5, 1.0}) {
      const double u = u0 + (u1 - u0) * s;
      const double v = v0 + (v1 - v0) * t;
      if (a->Value(u, v).Distance(b->Value(u, v)) > 1.0e-7) {
        return false;
      }
    }
  }
  return true;
}

// A copy of the body with faces moved onto the surfaces of the given faces
// (continued B-splines, which hold them at the same parameters), so that
// walls on those surfaces merge with them. A face whose surface does not
// match stays as it is.
ShapePtr on_surfaces(const Shape& body, const std::vector<std::pair<int, TopoDS_Face>>& moves) {
  BRepBuilderAPI_Copy copier(body.occt(), true, false);
  BRep_Builder builder;
  for (const auto& [index, wall] : moves) {
    const TopoDS_Face face = TopoDS::Face(copier.Modified(body.face(index)).First());
    TopLoc_Location location;
    const occ::handle<Geom_Surface> old = BRep_Tool::Surface(face, location);
    TopLoc_Location wall_location;
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(wall, wall_location);
    if (!(location == wall_location) || !same_parameters(face, old, surface)) {
      continue;
    }
    ShapeMap edges;
    TopExp::MapShapes(face, TopAbs_EDGE, edges);
    for (int i = 1; i <= edges.Extent(); ++i) {
      const TopoDS_Edge edge = TopoDS::Edge(edges(i).Oriented(TopAbs_FORWARD));
      const double tolerance = BRep_Tool::Tolerance(edge);
      double first = 0;
      double last = 0;
      if (BRep_Tool::IsClosed(edge, face)) {
        const occ::handle<Geom2d_Curve> forward =
            BRep_Tool::CurveOnSurface(edge, face, first, last);
        const occ::handle<Geom2d_Curve> reversed =
            BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Reversed()), face, first, last);
        builder.UpdateEdge(edge, forward, reversed, surface, location, tolerance);
      } else {
        const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
        if (curve.IsNull()) {
          continue;
        }
        builder.UpdateEdge(edge, curve, surface, location, tolerance);
      }
      builder.Range(edge, surface, location, first, last);
    }
    builder.UpdateFace(face, surface, location, BRep_Tool::Tolerance(face));
  }
  std::vector<Shape::NamedFace> named;
  for (int i = 0; i < body.face_count(); ++i) {
    named.push_back({copier.Modified(body.face(i)).First(), body.face_names(i)});
  }
  return std::make_shared<Shape>(copier.Shape(), named);
}

// The images of a face in an operation's result: its pieces, or itself.
template <class Operation>
std::vector<TopoDS_Shape> images_in(Operation& operation, const TopoDS_Shape& face) {
  if (operation.IsDeleted(face)) {
    return {};
  }
  const NCollection_List<TopoDS_Shape>& modified = operation.Modified(face);
  if (modified.IsEmpty()) {
    return {face};
  }
  return {modified.begin(), modified.end()};
}

// The faces of the body next to the replaced ones (sharing an edge).
std::vector<int> neighbours_of(const Shape& body, const std::set<int>& faces) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>
      ancestors;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, ancestors);
  std::vector<int> result;
  for (int f : faces) {
    for (TopExp_Explorer it(body.face(f), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge) || !ancestors.Contains(edge)) {
        continue;
      }
      for (const TopoDS_Shape& other : ancestors.FindFromKey(edge)) {
        const int n = body.face_index(other);
        if (n >= 0 && faces.count(n) == 0 &&
            std::find(result.begin(), result.end(), n) == result.end()) {
          result.push_back(n);
        }
      }
    }
  }
  return result;
}

// The share of the cell's volume inside the body.
// The volume of a shape integrated to a relative 1e-9 (whole cells,
// mitcad#3852).
double precise_volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1.0e-9, true);
  return std::abs(props.Mass());
}

// The volume of a cell the quick integration gave none (mitcad#7003: the ring
// of 1.8 mm3 and 0.02 mm between a barrel's side and the surface drafted from
// its widest circle; on a surface of many poles volume_of is out by a
// thousandth of the body's volume, more than such a cell has), integrated
// to a relative 1e-9; 0 for a cell with no thickness and for one that is not
// a solid's inside.
double thin_cell_volume(const TopoDS_Shape& cell) {
  GProp_GProps volume;
  BRepGProp::VolumeProperties(cell, volume, 1.0e-9, true);
  GProp_GProps area;
  BRepGProp::SurfaceProperties(cell, area);
  return volume.Mass() > kThinCell * 0.5 * std::abs(area.Mass()) ? volume.Mass() : 0.0;
}

// Whether a cell's `volume` is less than the quick integration may be out by,
// either way, on a cell with free-form faces (mitcad#7198): every face's
// share of the volume is up to its area times the cell's size, and so is the
// error. The size is the cell's own (mitcad#7417): box_of takes a B-spline
// face by its surface's poles, and a drafted surface is one span along its
// rulings, so the box of a small piece of it reached as far as the whole
// surface. Cells of ordinary thickness were measured precisely for that, and
// the space round the other cells was integrated for seconds. That box is
// never smaller than the cell, so a volume it leaves certain needs no closer
// one.
bool below_quick_error(const TopoDS_Shape& cell, double volume) {
  GProp_GProps area;
  BRepGProp::SurfaceProperties(cell, area);
  const double per_size = 0.5 * kUncertainCell * std::abs(area.Mass());
  if (volume >= per_size * diagonal(box_of(cell))) {
    return false;
  }
  Bnd_Box own;
  BRepBndLib::AddOptimal(cell, own, false, false);
  return own.IsVoid() || volume < per_size * diagonal(own);
}

// Whether that is as much as the cell has: the cell has a free-form face and
// is thin for its size (a cell of 437 mm3 beside a barrel's drafted face
// measured 446). A thin cell given a volume by the quick integration, its
// part inside the body given none, would be taken for one outside the body
// and be added to it, not removed.
bool quick_volume_uncertain(const TopoDS_Shape& cell, double quick) {
  bool free_form = false;
  for (TopExp_Explorer f(cell, TopAbs_FACE); f.More() && !free_form; f.Next()) {
    free_form = BRepAdaptor_Surface(TopoDS::Face(f.Current()), false).GetType() == GeomAbs_BSplineSurface;
  }
  return free_form && below_quick_error(cell, quick);
}

// The volume of a piece that decides what becomes of it: the quick
// integration's, or where that gives none or may be out by as much
// (quick_volume_uncertain) the precise one (`precise`; 0 for a piece with no
// thickness).
struct PieceVolume {
  double volume = 0.0;
  bool precise = false;
};

PieceVolume piece_volume(const TopoDS_Shape& piece) {
  if (!TopExp_Explorer(piece, TopAbs_SOLID).More()) {
    return {};
  }
  const double quick = volume_of(piece);
  if (quick > 0.0 && !quick_volume_uncertain(piece, quick)) {
    return {quick, false};
  }
  const double precise = thin_cell_volume(piece);
  detail::shell_trace("region: a piece of volume " + std::to_string(quick) + " by the quick integration is " +
                      std::to_string(precise));
  return {precise, precise > 0.0};
}

// The part of the cell inside the body; null where the boolean operation
// fails.
std::optional<TopoDS_Shape> common_part(const Shape& body, const TopoDS_Shape& cell) {
  BRepAlgoAPI_Common common;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(body.occt());
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(cell);
  common.SetArguments(arguments);
  common.SetTools(tools);
  common.SetNonDestructive(true);
  detail::build(common);
  if (!common.IsDone() || common.HasErrors()) {
    return std::nullopt;
  }
  return common.Shape();
}

// The volume of the part of the cell inside the body, `precise` to a
// relative 1e-9; null where the boolean operation fails.
std::optional<double> volume_inside(const Shape& body, const TopoDS_Shape& cell, bool precise) {
  const std::optional<TopoDS_Shape> common = common_part(body, cell);
  if (!common) {
    return std::nullopt;
  }
  return precise ? precise_volume(*common) : volume_of(*common);
}

// The volume two bodies share (piece_volume); null where the boolean
// operation fails.
std::optional<double> shared_volume(const Shape& body, const TopoDS_Shape& cell) {
  const std::optional<TopoDS_Shape> common = common_part(body, cell);
  return common ? std::optional<double>(piece_volume(*common).volume) : std::nullopt;
}

double inside_share(const Shape& body, const TopoDS_Shape& cell, double cell_volume) {
  if (const std::optional<double> inside = volume_inside(body, cell, false)) {
    return *inside / cell_volume;
  }
  // The middle of the cell, when the boolean operation fails.
  GProp_GProps props;
  BRepGProp::VolumeProperties(cell, props);
  BRepClass3d_SolidClassifier classifier(body.occt(), props.CentreOfMass(), Precision::Confusion());
  return classifier.State() == TopAbs_IN ? 1.0 : 0.0;
}

// (Defined with the regions the moved faces enclose, below.)
std::optional<gp_Pnt> point_in(const TopoDS_Shape& solid);

// Whether the cell of a division of space lies wholly inside the body
// (true) or wholly outside it (false), without a boolean operation with the
// whole body (mitcad#6822). `others` are the body's faces that did not take
// part in the division, with their boxes. A face that did take part lies on
// the cells' boundaries and nowhere inside a cell, so the body's surface can
// run through this cell only on one of the others: where none of them has a
// part in the cell, all of the cell is on the side one point of it is on
// (`body` classifies it). Null where one of them reaches the cell or touches
// it along a face, or where the point does not tell: the caller measures the
// cell's share then.
std::optional<bool> side_of_whole_cell(const TopoDS_Shape& cell,
                                       const std::vector<std::pair<TopoDS_Face, Bnd_Box>>& others,
                                       BRepClass3d_SolidClassifier& body) {
  const Bnd_Box box = box_of(cell);
  // The faces near the cell as one argument: the operation does not
  // intersect the body's faces with each other.
  BRep_Builder builder;
  TopoDS_Compound nearby;
  builder.MakeCompound(nearby);
  bool any = false;
  for (const auto& [face, around] : others) {
    if (!box.IsOut(around)) {
      builder.Add(nearby, face);
      any = true;
    }
  }
  if (any) {
    BRepAlgoAPI_Common common;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(nearby);
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(cell);
    common.SetArguments(arguments);
    common.SetTools(tools);
    common.SetNonDestructive(true);
    detail::build(common);
    if (!common.IsDone() || common.HasErrors() || TopExp_Explorer(common.Shape(), TopAbs_FACE).More()) {
      return std::nullopt;
    }
  }
  const std::optional<gp_Pnt> point = point_in(cell);
  if (!point) {
    return std::nullopt;
  }
  body.Perform(*point, Precision::Confusion());
  switch (body.State()) {
  case TopAbs_IN:
    return true;
  case TopAbs_OUT:
    return false;
  default:
    return std::nullopt;
  }
}

// Whether the faces, oriented as in the solids they come from, bound one
// solid without a hollow: each edge (but the degenerated ones) used twice,
// once each way, and all of them connected through their edges.
bool bound_one_solid(const std::vector<Shape::NamedFace>& faces) {
  ShapeMap edges;
  std::vector<std::array<int, 2>> uses;           // of each edge, forward and reversed
  std::vector<std::vector<std::size_t>> faces_at; // of each edge
  std::vector<std::vector<std::size_t>> edges_of(faces.size());
  for (std::size_t f = 0; f < faces.size(); ++f) {
    for (TopExp_Explorer it(faces[f].face, TopAbs_EDGE); it.More(); it.Next()) {
      if (BRep_Tool::Degenerated(TopoDS::Edge(it.Current()))) {
        continue;
      }
      const TopAbs_Orientation way = it.Current().Orientation();
      if (way != TopAbs_FORWARD && way != TopAbs_REVERSED) {
        return false;
      }
      const std::size_t e = static_cast<std::size_t>(edges.Add(it.Current())) - 1;
      if (e == uses.size()) {
        uses.push_back({0, 0});
        faces_at.emplace_back();
      }
      ++uses[e][way == TopAbs_FORWARD ? 0 : 1];
      faces_at[e].push_back(f);
      edges_of[f].push_back(e);
    }
  }
  if (faces.empty() ||
      std::any_of(uses.begin(), uses.end(), [](const auto& use) { return use[0] != 1 || use[1] != 1; })) {
    return false;
  }
  std::vector<bool> reached(faces.size(), false);
  std::vector<std::size_t> open{0};
  reached[0] = true;
  std::size_t count = 1;
  while (!open.empty()) {
    const std::size_t f = open.back();
    open.pop_back();
    for (const std::size_t e : edges_of[f]) {
      for (const std::size_t next : faces_at[e]) {
        if (!reached[next]) {
          reached[next] = true;
          ++count;
          open.push_back(next);
        }
      }
    }
  }
  return count == faces.size();
}

// The faces round two solids of one division of space taken together: the
// faces they share left out. None where they share no face, or where the
// rest does not bound one solid.
std::optional<std::vector<Shape::NamedFace>> faces_round_both(const std::vector<Shape::NamedFace>& a,
                                                              const std::vector<Shape::NamedFace>& b) {
  ShapeMap in_a;
  ShapeMap in_b;
  for (const Shape::NamedFace& face : a) {
    in_a.Add(face.face);
  }
  for (const Shape::NamedFace& face : b) {
    in_b.Add(face.face);
  }
  if (static_cast<std::size_t>(in_a.Extent()) != a.size() || static_cast<std::size_t>(in_b.Extent()) != b.size()) {
    return std::nullopt; // (a face with the solid on both its sides)
  }
  std::vector<Shape::NamedFace> rest;
  for (const Shape::NamedFace& face : a) {
    if (!in_b.Contains(face.face)) {
      rest.push_back(face);
    }
  }
  if (rest.size() == a.size()) {
    return std::nullopt;
  }
  for (const Shape::NamedFace& face : b) {
    if (!in_a.Contains(face.face)) {
      rest.push_back(face);
    }
  }
  if (!bound_one_solid(rest)) {
    return std::nullopt;
  }
  return rest;
}

// The cells of one division of space, those that lie face to face as one
// solid, the faces between them left out (mitcad#6822). The division gave
// neighbours the same face, so their union needs no intersection: it is the
// solid the rest of their faces bound. A cell with no such neighbour stays
// as it is.
std::vector<ShapePtr> cells_face_to_face(const std::vector<ShapePtr>& cells) {
  const auto faces_of = [](const Shape& cell) {
    std::vector<Shape::NamedFace> faces;
    for (TopExp_Explorer f(cell.occt(), TopAbs_FACE); f.More(); f.Next()) {
      const int index = cell.face_index(f.Current());
      faces.push_back({f.Current(), index >= 0 ? cell.face_names(index) : NameList{}});
    }
    return faces;
  };
  std::vector<ShapePtr> result;
  std::vector<bool> taken(cells.size(), false);
  for (std::size_t i = 0; i < cells.size(); ++i) {
    if (taken[i]) {
      continue;
    }
    std::vector<Shape::NamedFace> faces = faces_of(*cells[i]);
    bool grown = false;
    for (bool again = true; again;) {
      again = false;
      for (std::size_t j = i + 1; j < cells.size(); ++j) {
        if (taken[j]) {
          continue;
        }
        if (std::optional<std::vector<Shape::NamedFace>> both = faces_round_both(faces, faces_of(*cells[j]))) {
          faces = std::move(*both);
          taken[j] = true;
          grown = true;
          again = true;
        }
      }
    }
    if (!grown) {
      result.push_back(cells[i]);
      continue;
    }
    BRep_Builder builder;
    TopoDS_Shell shell;
    builder.MakeShell(shell);
    for (const Shape::NamedFace& face : faces) {
      builder.Add(shell, face.face);
    }
    shell.Closed(true);
    TopoDS_Solid solid;
    builder.MakeSolid(solid);
    builder.Add(solid, shell);
    result.push_back(std::make_shared<Shape>(solid, faces));
  }
  return result;
}

// The shape with the cells added (fuse) or removed (cut), names carried;
// with `merge` the coincident faces merge (OCCT's SimplifyResult). With
// `one_division` the cells are cells of one division of space, which share
// the faces, edges and vertices where they meet: they go into the operation
// as one argument, which intersects them with the shape and not with each
// other (mitcad#6822), and the operation runs in parallel.
ShapePtr apply(BRepAlgoAPI_BooleanOperation&& operation, const Shape& shape,
               const std::vector<ShapePtr>& cells,
               const char* failure = "the body could not be joined with the region up to the target",
               bool merge = true, bool one_division = false) {
  // On a copy of the shape and the cells, which share its faces, as a
  // boolean operation (boolean.cpp): the face merge writes into the
  // sub-shapes the boolean kept, and the shape may be the body itself.
  std::vector<TopoDS_Shape> inputs{shape.occt()};
  if (one_division) {
    BRep_Builder builder;
    TopoDS_Compound together;
    builder.MakeCompound(together);
    for (const ShapePtr& cell : cells) {
      builder.Add(together, cell->occt());
    }
    inputs.push_back(together);
    operation.SetRunParallel(true);
  } else {
    for (const ShapePtr& cell : cells) {
      inputs.push_back(cell->occt());
    }
  }
  const InputCopy copy(inputs);
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(copy.shape(0));
  NCollection_List<TopoDS_Shape> tools;
  for (std::size_t i = 1; i < inputs.size(); ++i) {
    tools.Append(copy.shape(i));
  }
  operation.SetArguments(arguments);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  const std::string what = operation.Operation() == BOPAlgo_FUSE ? "region: the join" : "region: the cut";
  {
    TracedStep step(what);
    detail::build(operation);
    step.done();
  }
  if (!operation.IsDone() || operation.HasErrors()) {
    throw std::runtime_error(failure);
  }
  if (merge) {
    TracedStep step(what + "'s faces merged");
    operation.SimplifyResult();
    step.done();
  }
  FaceNamer namer(operation.Shape());
  namer.carry(operation, shape, copy);
  for (const ShapePtr& cell : cells) {
    namer.carry(operation, *cell, copy);
  }
  return namer.shape();
}

// True when the cell lies on the material side of the replaced faces: a
// point just off a piece of them into the cell is inside the body.
bool on_material_side(const Shape& body, const TopoDS_Shape& cell, const ShapeMap& source_images) {
  for (TopExp_Explorer f(cell, TopAbs_FACE); f.More(); f.Next()) {
    if (!source_images.Contains(f.Current())) {
      continue;
    }
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
    const BRepAdaptor_Surface surface(face);
    const double step = std::max(1.0e-4, 10.0 * BRep_Tool::Tolerance(face));
    for (const int cells : {5, 24}) {
      for (int a = 0; a < cells; ++a) {
        for (int b = 0; b < cells; ++b) {
          const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / cells,
                            v0 + (v1 - v0) * (b + 0.5) / cells);
          if (inside.Perform(uv) != TopAbs_IN) {
            continue;
          }
          gp_Pnt p;
          gp_Vec du;
          gp_Vec dv;
          surface.D1(uv.X(), uv.Y(), p, du, dv);
          gp_Vec normal = du.Crossed(dv);
          if (normal.Magnitude() < 1.0e-12) {
            continue;
          }
          normal.Normalize();
          // The side of the piece the cell is on, whichever way the face
          // is oriented in it.
          for (const double side : {1.0, -1.0}) {
            const gp_Pnt off = p.Translated(normal * (side * step));
            BRepClass3d_SolidClassifier in_cell(cell, off, Precision::Confusion());
            if (in_cell.State() == TopAbs_IN) {
              BRepClass3d_SolidClassifier in_body(body.occt(), off, Precision::Confusion());
              return in_body.State() == TopAbs_IN;
            }
          }
        }
      }
    }
  }
  return false;
}

int solid_count(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The face on the part of its surface its edges span (its parameter
// bounds), on the face's own surface and with its location: a face with
// the notch or hole a joined feature left in it, filled over the
// feature's foot again. Null where the surface gives no such face.
std::optional<TopoDS_Face> filled(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  if (surface.IsNull()) {
    return std::nullopt;
  }
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  if (!(u1 - u0 > Precision::PConfusion()) || !(v1 - v0 > Precision::PConfusion())) {
    return std::nullopt;
  }
  return face_on(surface, u0, u1, v0, v1, location);
}

// A face of the body behind the region the replaced faces sweep, filled
// over the foot of the feature the faces end (filled), with its names.
struct Behind {
  TopoDS_Face face;
  NameList names;
};

// The faces of the body a feature that the replaced faces end stands on
// (mitcad#2742, GitHub mitcad/Mitcad#817): those that share edges with
// the faces' neighbours on two or more of the walls (`wall_of`, the wall
// each of `neighbours` lies on), such as the curved wall a rib's sides and
// top run into. Not the faces themselves or their neighbours, and none on
// the surface of a wall, the target or a replaced face (`skip`): the
// region lies on those already.
std::vector<Behind> faces_behind(const Shape& body, const std::set<int>& sources,
                                 const std::vector<int>& neighbours, const std::vector<int>& wall_of,
                                 const std::vector<TopoDS_Face>& skip) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>
      ancestors;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, ancestors);
  // Each face beside the neighbours, with the walls it meets.
  std::map<int, std::set<int>> beside;
  for (std::size_t k = 0; k < neighbours.size(); ++k) {
    for (TopExp_Explorer it(body.face(neighbours[k]), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge) || !ancestors.Contains(edge)) {
        continue;
      }
      for (const TopoDS_Shape& other : ancestors.FindFromKey(edge)) {
        const int f = body.face_index(other);
        if (f >= 0 && sources.count(f) == 0 &&
            std::find(neighbours.begin(), neighbours.end(), f) == neighbours.end()) {
          beside[f].insert(wall_of[k]);
        }
      }
    }
  }
  std::vector<Behind> result;
  for (const auto& [f, walls] : beside) {
    if (walls.size() < 2) {
      continue;
    }
    const TopoDS_Face& face = body.face(f);
    if (std::any_of(skip.begin(), skip.end(), [&](const TopoDS_Face& other) { return lies_on(face, other); })) {
      continue;
    }
    if (const std::optional<TopoDS_Face> patch = filled(face)) {
      result.push_back({*patch, body.face_names(f)});
    }
  }
  return result;
}

// The part of a cell to remove from the body that ends at the faces behind
// it (mitcad#2742): the cell split by those faces (filled), the pieces that
// hold a piece of the replaced faces (`source_images`). The pieces past a
// face behind are the material the feature stands on (a curved wall where
// a rib's end is moved into it, and the space past that wall), which
// stays. The images of the cell's faces on the target and the walls are
// added to `target_images` and `wall_images`, the kept pieces' faces on a
// face behind to `behind_images` with that face's names in
// `behind_names`. The cell itself where no face behind divides it.
TopoDS_Shape trimmed_behind(const TopoDS_Shape& cell, const std::vector<Behind>& behind,
                            const ShapeMap& source_images, ShapeMap& target_images,
                            std::vector<ShapeMap>& wall_images, ShapeMap& behind_images,
                            std::vector<NameList>& behind_names) {
  const Bnd_Box around = box_of(cell);
  NCollection_List<TopoDS_Shape> tools;
  std::vector<std::size_t> used;
  for (std::size_t b = 0; b < behind.size(); ++b) {
    if (!box_of(behind[b].face).IsOut(around)) {
      tools.Append(behind[b].face);
      used.push_back(b);
    }
  }
  if (tools.IsEmpty()) {
    return cell;
  }
  BRepAlgoAPI_Splitter splitter;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(cell);
  splitter.SetArguments(arguments);
  splitter.SetTools(tools);
  splitter.SetNonDestructive(true);
  splitter.SetRunParallel(false);
  detail::build(splitter);
  const char* failure = "the region the faces sweep could not be trimmed where it meets the faces behind it";
  if (!splitter.IsDone() || splitter.HasErrors()) {
    throw std::runtime_error(failure);
  }
  // The pieces of the replaced faces in the split cell.
  ShapeMap touching;
  for (TopExp_Explorer f(cell, TopAbs_FACE); f.More(); f.Next()) {
    if (source_images.Contains(f.Current())) {
      for (const TopoDS_Shape& image : images_in(splitter, f.Current())) {
        touching.Add(image);
      }
    }
  }
  int pieces = 0;
  std::vector<TopoDS_Shape> kept;
  for (TopExp_Explorer it(splitter.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
    ++pieces;
    for (TopExp_Explorer f(it.Current(), TopAbs_FACE); f.More(); f.Next()) {
      if (touching.Contains(f.Current())) {
        kept.push_back(it.Current());
        break;
      }
    }
  }
  if (kept.empty()) {
    throw std::runtime_error(failure);
  }
  if (static_cast<int>(kept.size()) == pieces) {
    return cell;
  }
  // The names' maps follow the faces into the pieces.
  std::vector<std::pair<TopoDS_Shape, int>> images; // -1 the target, w a wall
  for (TopExp_Explorer f(cell, TopAbs_FACE); f.More(); f.Next()) {
    int on = -2;
    if (target_images.Contains(f.Current())) {
      on = -1;
    } else {
      for (std::size_t w = 0; w < wall_images.size(); ++w) {
        if (wall_images[w].Contains(f.Current())) {
          on = static_cast<int>(w);
          break;
        }
      }
    }
    if (on > -2) {
      for (const TopoDS_Shape& image : images_in(splitter, f.Current())) {
        images.emplace_back(image, on);
      }
    }
  }
  for (const auto& [image, on] : images) {
    (on < 0 ? target_images : wall_images[static_cast<std::size_t>(on)]).Add(image);
  }
  for (const std::size_t b : used) {
    for (const TopoDS_Shape& image : images_in(splitter, behind[b].face)) {
      if (behind_images.FindIndex(image) == 0) {
        behind_images.Add(image);
        behind_names.push_back(behind[b].names);
      }
    }
  }
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const TopoDS_Shape& piece : kept) {
    builder.Add(compound, piece);
  }
  return compound;
}

// The levels of the replaced faces along the target plane's normal, from
// the target plane, with the target's own (zero): the lowest and the
// highest. None unless every replaced face is planar and parallel to the
// target (faces moved along their normal, mitcad#4427).
std::optional<std::pair<double, double>> source_levels(const Shape& body, const std::set<int>& sources,
                                                       const gp_Pln& target) {
  const gp_Dir normal = target.Axis().Direction();
  double low = 0.0;
  double high = 0.0;
  for (int f : sources) {
    const std::optional<gp_Pln> plane = face_plane(body.face(f));
    if (!plane || !plane->Axis().Direction().IsParallel(normal, 1.0e-9)) {
      return std::nullopt;
    }
    const double level = gp_Vec(target.Location(), plane->Location()).Dot(gp_Vec(normal));
    low = std::min(low, level);
    high = std::max(high, level);
  }
  return std::make_pair(low, high);
}

// True when the cell lies between the levels along the target plane's
// normal (source_levels), its curved faces included.
bool between_levels(const TopoDS_Shape& cell, const gp_Pln& target, const std::pair<double, double>& levels) {
  gp_Trsf local;
  local.SetTransformation(target.Position());
  Bnd_Box box;
  BRepBndLib::AddOptimal(BRepBuilderAPI_Transform(cell, local, true).Shape(), box, false, false);
  if (box.IsVoid()) {
    return false;
  }
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  box.Get(x0, y0, z0, x1, y1, z1);
  const double tolerance = 1.0e-3 * (levels.second - levels.first) + Precision::Confusion();
  return z0 >= levels.first - tolerance && z1 <= levels.second + tolerance;
}

// True when the cell runs on past the target, on its side away from the
// faces (source_levels, the faces all on one side of the target).
bool past_target(const TopoDS_Shape& cell, const gp_Pln& target, const std::pair<double, double>& levels) {
  gp_Trsf local;
  local.SetTransformation(target.Position());
  Bnd_Box box;
  BRepBndLib::AddOptimal(BRepBuilderAPI_Transform(cell, local, true).Shape(), box, false, false);
  if (box.IsVoid()) {
    return false;
  }
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  box.Get(x0, y0, z0, x1, y1, z1);
  const double tolerance = 1.0e-3 * (levels.second - levels.first) + Precision::Confusion();
  return levels.first < 0.0 ? z1 > tolerance : z0 < -tolerance;
}

// The shape's bounding box as text, for the trace (nothing without it).
std::string box_text(const TopoDS_Shape& shape) {
  if (!shell_tracing()) {
    return {};
  }
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  if (box.IsVoid()) {
    return "an empty box";
  }
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  box.Get(x0, y0, z0, x1, y1, z1);
  char text[200];
  std::snprintf(text, sizeof text, "x %.6f..%.6f y %.6f..%.6f z %.6f..%.6f", x0, x1, y0, y1, z0, z1);
  return text;
}

double face_area(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return std::abs(props.Mass());
}

// With the shell trace on: what the checker finds wrong in `shape` after
// `step`, the face it is about with its surface type, area, box and every
// edge's ends in that face's parameters (an end that does not meet the
// next edge's start is where its wire is open), mitcad#4427.
void trace_validity(const std::string& step, const TopoDS_Shape& shape) {
  if (!detail::shell_tracing()) {
    return;
  }
  const std::optional<CheckFinding> finding = check_finding(shape);
  if (!finding) {
    int solids = 0;
    for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
      ++solids;
    }
    detail::shell_trace("region: " + step + " is valid, " + std::to_string(solids) + " solid(s)");
    return;
  }
  detail::shell_trace("region: " + step + " is invalid" + finding->text);
  // The edges of a shell in more than two of its faces (mitcad#4427: the
  // half ring's shell with such an edge), with their faces' surface types.
  int shown = 0;
  for (TopExp_Explorer s(shape, TopAbs_SHELL); s.More() && shown < 8; s.Next()) {
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
    TopExp::MapShapesAndAncestors(s.Current(), TopAbs_EDGE, TopAbs_FACE, faces_of);
    for (int e = 1; e <= faces_of.Extent() && shown < 8; ++e) {
      const NCollection_List<TopoDS_Shape>& faces = faces_of(e);
      if (faces.Extent() <= 2 || BRep_Tool::Degenerated(TopoDS::Edge(faces_of.FindKey(e)))) {
        continue;
      }
      ++shown;
      std::string types;
      for (const TopoDS_Shape& f : faces) {
        types += " " + std::to_string(static_cast<int>(BRepAdaptor_Surface(TopoDS::Face(f), false).GetType()));
      }
      detail::shell_trace("region: an edge in " + std::to_string(faces.Extent()) + " faces (surface types" + types +
                          "), tolerance " + std::to_string(BRep_Tool::Tolerance(TopoDS::Edge(faces_of.FindKey(e)))) +
                          ", " + box_text(faces_of.FindKey(e)));
    }
  }
  const TopoDS_Shape face_shape = finding->face();
  if (face_shape.IsNull()) {
    return;
  }
  const TopoDS_Face face = TopoDS::Face(face_shape);
  const BRepAdaptor_Surface surface(face, false);
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  char text[256];
  std::snprintf(text, sizeof text, "region: its face: surface type %d, u %.6f..%.6f, v %.6f..%.6f, area %.6f mm2, ",
                static_cast<int>(surface.GetType()), u0, u1, v0, v1, face_area(face));
  detail::shell_trace(text + box_text(face));
  for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
    detail::shell_trace("region: a wire");
    for (TopExp_Explorer e(w.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(e.Current());
      double first = 0, last = 0;
      const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
      if (curve.IsNull()) {
        detail::shell_trace("region:   an edge with no curve on the face, " + box_text(edge));
        continue;
      }
      const bool forward = edge.Orientation() != TopAbs_REVERSED;
      const gp_Pnt2d a = curve->Value(forward ? first : last);
      const gp_Pnt2d b = curve->Value(forward ? last : first);
      std::snprintf(text, sizeof text, "region:   edge (%.6f, %.6f) -> (%.6f, %.6f)%s%s, ", a.X(), a.Y(), b.X(),
                    b.Y(), BRep_Tool::IsClosed(edge, face) ? " seam" : "",
                    BRep_Tool::Degenerated(edge) ? " degenerate" : "");
      detail::shell_trace(text + box_text(edge));
    }
  }
}

// The part of a cell of the second division that runs on past the target
// (mitcad#4427: its piece of the target lost in the division, the plane
// past the target closing it): the cell split by the target plane, the
// pieces that hold a piece of the replaced faces (`source_images`). Their
// faces on the target are added to `target_images`, those on the walls to
// `wall_images`. None when the target does not divide the cell.
std::optional<TopoDS_Shape> split_at_target(const TopoDS_Shape& cell, const gp_Pln& target,
                                            const ShapeMap& source_images, ShapeMap& target_images,
                                            std::vector<ShapeMap>& wall_images) {
  Bnd_Box around = box_of(cell);
  around.Enlarge(0.25 * std::max(1.0, diagonal(around)));
  const TopoDS_Face cut = plane_face(target, around);
  BRepAlgoAPI_Splitter splitter;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(cell);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(cut);
  splitter.SetArguments(arguments);
  splitter.SetTools(tools);
  splitter.SetNonDestructive(true);
  splitter.SetRunParallel(false);
  detail::build(splitter);
  if (!splitter.IsDone() || splitter.HasErrors()) {
    detail::shell_trace("region: the split at the target failed");
    return std::nullopt;
  }
  ShapeMap touching;
  for (TopExp_Explorer f(cell, TopAbs_FACE); f.More(); f.Next()) {
    if (source_images.Contains(f.Current())) {
      for (const TopoDS_Shape& image : images_in(splitter, f.Current())) {
        touching.Add(image);
      }
    }
  }
  int pieces = 0;
  std::vector<TopoDS_Shape> kept;
  for (TopExp_Explorer it(splitter.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
    ++pieces;
    for (TopExp_Explorer f(it.Current(), TopAbs_FACE); f.More(); f.Next()) {
      if (touching.Contains(f.Current())) {
        kept.push_back(it.Current());
        break;
      }
    }
  }
  if (kept.empty() || static_cast<int>(kept.size()) == pieces) {
    detail::shell_trace("region: the target divides the cell into " + std::to_string(pieces) + " part(s), " +
                        std::to_string(kept.size()) + " of them at the faces");
    return std::nullopt;
  }
  ShapeMap kept_faces;
  for (const TopoDS_Shape& piece : kept) {
    TopExp::MapShapes(piece, TopAbs_FACE, kept_faces);
  }
  // The names' maps follow the faces into the pieces.
  for (TopExp_Explorer f(cell, TopAbs_FACE); f.More(); f.Next()) {
    for (ShapeMap& images : wall_images) {
      if (images.Contains(f.Current())) {
        for (const TopoDS_Shape& image : images_in(splitter, f.Current())) {
          images.Add(image);
        }
        break;
      }
    }
  }
  // The pieces' faces on the target: the plane's pieces inside the cell
  // (no replaced face or wall lies on it).
  for (int i = 1; i <= kept_faces.Extent(); ++i) {
    const TopoDS_Face& face = TopoDS::Face(kept_faces(i));
    if (!touching.Contains(face) && lies_on(face, cut)) {
      target_images.Add(face);
    }
  }
  if (kept.size() == 1) {
    return kept.front();
  }
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const TopoDS_Shape& piece : kept) {
    builder.Add(compound, piece);
  }
  return TopoDS_Shape(compound);
}

// The one solid the faces bound together, no two of them crossing, only
// meeting along their edges, with their names; pieces of one surface side by
// side merged, as after the booleans, where that keeps the body valid. Null
// where they do not bound one solid, or where one of them is no part of it.
ShapePtr bounded_by(const std::vector<Shape::NamedFace>& faces) {
  std::vector<TopoDS_Shape> inputs;
  for (const Shape::NamedFace& face : faces) {
    inputs.push_back(face.face);
  }
  // On copies, which share what the faces share: the merge writes into the
  // edges it keeps.
  const InputCopy copy(inputs);
  BOPAlgo_MakerVolume maker;
  for (std::size_t i = 0; i < inputs.size(); ++i) {
    maker.AddArgument(copy.shape(i));
  }
  maker.SetNonDestructive(true);
  maker.SetAvoidInternalShapes(true);
  maker.SetIntersect(true);
  // Their edges made common, the faces not intersected with each other.
  maker.SetGlue(BOPAlgo_GlueShift);
  detail::interruptible([&](const Message_ProgressRange& range) { maker.Perform(range); });
  if (maker.HasErrors()) {
    detail::shell_trace("region: the faces round the body do not close");
    return nullptr;
  }
  TopExp_Explorer solids(maker.Shape(), TopAbs_SOLID);
  if (!solids.More()) {
    detail::shell_trace("region: the faces round the body bound no solid");
    return nullptr;
  }
  const TopoDS_Shape solid = solids.Current();
  solids.Next();
  if (solids.More()) {
    detail::shell_trace("region: the faces round the body bound several solids");
    return nullptr;
  }
  FaceNamer pieces(solid);
  for (std::size_t i = 0; i < inputs.size(); ++i) {
    bool used = false;
    for (const TopoDS_Shape& image : images_in(maker, copy.shape(i))) {
      if (!pieces.contains(image)) {
        continue;
      }
      used = true;
      for (const std::string& name : faces[i].names) {
        pieces.add(image, name);
      }
    }
    if (!used) {
      detail::shell_trace("region: a face round the body is no part of the solid, " + box_text(inputs[i]));
      return nullptr;
    }
  }
  try {
    ShapeUpgrade_UnifySameDomain unify(solid, true, true, true);
    unify.Build();
    const TopoDS_Shape merged = unify.Shape();
    const occ::handle<BRepTools_History> history = unify.History();
    if (!merged.IsNull() && !history.IsNull() && solid_count(merged) == 1 && !check_finding(merged)) {
      FaceNamer namer(merged);
      namer.adopt(pieces, [&](const TopoDS_Shape& face) -> TopoDS_Shape {
        const NCollection_List<TopoDS_Shape>& images = history->Modified(face);
        return images.IsEmpty() ? TopoDS_Shape() : images.First();
      });
      return namer.shape();
    }
    detail::shell_trace("region: the faces round the body stay in pieces, their merge breaks it");
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& failure) {
    detail::shell_trace(std::string("region: the faces round the body stay in pieces, their merge failed: ") +
                        failure.what());
  }
  return pieces.shape();
}

} // namespace

TopoDS_Face continued_face(const TopoDS_Face& face, const Bnd_Box& around) { return extended(face, around); }

ShapePtr replace_by_slab(const Shape& body, const std::vector<int>& faces, const Tool& target,
                         const std::string& name, bool name_walls, bool trim_behind, bool whole_cells,
                         bool along_curves, bool cells_together) {
  std::set<int> sources(faces.begin(), faces.end());
  // The target's faces as given.
  std::vector<TopoDS_Face> given;
  switch (target.kind) {
  case Tool::Kind::Plane:
    break;
  case Tool::Kind::Face:
  case Tool::Kind::Body: {
    if (!target.shape) {
      throw std::invalid_argument("the target has no body");
    }
    if (target.kind == Tool::Kind::Body && target.shape->occt().IsSame(body.occt())) {
      throw std::invalid_argument("the target must not be the body itself");
    }
    const std::vector<int> found =
        target.kind == Tool::Kind::Face
            ? resolve_faces(*target.shape, {target.face}, "target faces")
            : [&] {
                std::vector<int> all;
                for (int f = 0; f < target.shape->face_count(); ++f) {
                  all.push_back(f);
                }
                return all;
              }();
    for (int f : found) {
      given.push_back(target.shape->face(f));
    }
    if (given.empty()) {
      throw std::invalid_argument("the target body has no faces");
    }
    break;
  }
  case Tool::Kind::Curves:
    throw std::invalid_argument("the target must be a plane, a face or a body");
  }

  // The region the faces are continued through: the body and the target,
  // enlarged.
  Bnd_Box around = box_of(body.occt());
  for (const TopoDS_Face& face : given) {
    around.Add(box_of(face));
  }
  around.Enlarge(0.25 * std::max(1.0, diagonal(around)));

  // The target: a plane across the box, one face continued along its
  // surface, several faces as they are.
  std::vector<TopoDS_Shape> target_faces;
  if (target.kind == Tool::Kind::Plane) {
    target_faces.push_back(plane_face(target.plane, around));
  } else if (given.size() == 1) {
    target_faces.push_back(extended(given.front(), around));
  } else {
    target_faces.assign(given.begin(), given.end());
  }

  // Already on the target: only the names change.
  const auto lies_on_target = [&](int f) {
    return std::any_of(target_faces.begin(), target_faces.end(), [&](const TopoDS_Shape& t) {
      return lies_on(body.face(f), TopoDS::Face(t));
    });
  };
  std::set<int> on_target_faces;
  {
    TracedStep step("region: whether the faces lie on the target already");
    for (int f : sources) {
      if (lies_on_target(f)) {
        on_target_faces.insert(f);
      }
    }
    step.done();
  }
  if (on_target_faces.size() == sources.size()) {
    std::vector<Shape::NamedFace> named;
    for (int i = 0; i < body.face_count(); ++i) {
      named.push_back({body.face(i), sources.count(i) > 0 ? NameList{name} : body.face_names(i)});
    }
    return std::make_shared<Shape>(body.occt(), named);
  }
  // Some of them already on the target (mitcad#5749: the crests of a
  // thread modeled as grooves lie on the cylinder of the plain hole that
  // takes the grooves' place): those stay as they are and take the
  // target's name. They neither divide space nor close the cells as walls,
  // and neither do the neighbours on the target (the plain hole beyond the
  // thread): the target closes the cells there. Given to the division, such
  // a face's pieces were the target's pieces too, the cells on both its
  // sides (the inside of the hole among them) held a piece of the faces, and
  // the face itself stayed in the result.
  for (int f : on_target_faces) {
    sources.erase(f);
  }

  // The neighbours continued along their surfaces; neighbours on one
  // surface share the first one's continuation.
  struct Wall {
    TopoDS_Face face;
    NameList names;
  };
  std::vector<Wall> walls;
  // Neighbours whose walls are on a continued copy of their surface
  // (B-splines): the merge after the boolean operations joins such faces
  // only on the same surface, so the body's faces move onto the copy.
  std::vector<std::pair<int, TopoDS_Face>> moves;
  std::vector<int> neighbours = neighbours_of(body, sources);
  if (!on_target_faces.empty()) {
    neighbours.erase(std::remove_if(neighbours.begin(), neighbours.end(),
                                    [&](int n) { return on_target_faces.count(n) > 0 || lies_on_target(n); }),
                     neighbours.end());
  }
  std::vector<int> wall_of; // the wall each neighbour lies on
  // The body's faces that divide space whole: the replaced ones and the
  // neighbours whose own continuation (or whole plane) is a wall.
  std::set<int> dividing(sources);
  std::optional<TracedStep> continuing;
  continuing.emplace("region: the neighbors continued");
  for (int n : neighbours) {
    const TopoDS_Face& face = body.face(n);
    auto wall = std::find_if(walls.begin(), walls.end(),
                             [&](const Wall& w) { return lies_on(face, w.face); });
    if (wall == walls.end()) {
      walls.push_back({extended(face, around, along_curves), body.face_names(n)});
      wall = walls.end() - 1;
      dividing.insert(n);
    } else if (face_plane(face)) {
      dividing.insert(n);
    }
    wall_of.push_back(static_cast<int>(wall - walls.begin()));
    TopLoc_Location a;
    TopLoc_Location b;
    if (!elementary(face) && BRep_Tool::Surface(wall->face, a) != BRep_Tool::Surface(face, b)) {
      moves.emplace_back(n, wall->face);
    }
  }
  continuing->done();
  continuing.reset();
  // A face of the body itself as the target (GitHub mitcad/Mitcad#674,
  // mitcad#2538: the ends of ribs that stick out of a rounded wall onto the
  // rounding): the new faces lie on the target's continued surface, a copy
  // of it, and the face itself (with any other face of the body on its
  // surface) on the original, so the merge after the boolean operations
  // left them apart where they are one smooth surface, a B-spline rounding
  // with the outlines of the replaced faces drawn on it. The body's faces
  // on the target's surface move onto the copy too (where it gives them the
  // same points at the same parameters, which on_surfaces checks), so that
  // the new faces merge with them. Planes merge by their geometry.
  if (given.size() == 1 && target_faces.size() == 1 && !target_faces.front().IsSame(given.front()) &&
      !face_plane(given.front())) {
    TopLoc_Location given_location;
    const occ::handle<Geom_Surface> given_surface = BRep_Tool::Surface(given.front(), given_location);
    const TopoDS_Face continued = TopoDS::Face(target_faces.front());
    for (int i = 0; i < body.face_count(); ++i) {
      if (sources.count(i) > 0 || std::any_of(moves.begin(), moves.end(), [i](const auto& move) {
            return move.first == i;
          })) {
        continue;
      }
      TopLoc_Location location;
      if (BRep_Tool::Surface(body.face(i), location) == given_surface && location == given_location) {
        moves.emplace_back(i, continued);
      }
    }
  }

  // Planar faces moved along their normal: the levels between which a cell
  // the walls close before the target lies (mitcad#4427).
  const std::optional<std::pair<double, double>> slab_levels =
      target.kind == Tool::Kind::Plane ? source_levels(body, sources, target.plane) : std::nullopt;

  // The cells the faces, the walls and the target divide space into. The
  // second division (mitcad#4427) is made where the first one lost pieces
  // of the faces or of the target (planar faces moved along their normal,
  // all on one side of the target): the target is built larger than the
  // walls, so that no line where it meets a wall ends where the wall ends,
  // and a plane past the target (`cap`) closes every column between the
  // levels, so that a column whose piece of the target the division lost is
  // still a cell, split at the target afterwards (split_at_target).
  struct Division {
    TopoDS_Shape cells;
    ShapeMap source_images;
    ShapeMap target_images;
    ShapeMap cap_images;
    std::vector<ShapeMap> wall_images;
    bool second = false;
  };
  const auto divide = [&](bool second) {
    Division division;
    division.second = second;
    std::vector<TopoDS_Shape> targets = target_faces;
    std::optional<TopoDS_Face> cap;
    if (second) {
      Bnd_Box larger = around;
      larger.Enlarge(0.5 * std::max(1.0, diagonal(around)));
      targets = {plane_face(target.plane, larger)};
      // Past the target, on the side away from the faces, half the faces'
      // reach from it.
      const gp_Dir normal = target.plane.Axis().Direction();
      const double reach = slab_levels->second - slab_levels->first;
      const double past = slab_levels->first < 0.0 ? 0.5 * reach : -0.5 * reach;
      cap = plane_face(target.plane.Translated(gp_Vec(normal) * past), larger);
    }
    // The walls; in the second division a wall that closes round its axis
    // is given in parts with no seam (without_seams): the division lost the
    // target in the column the seam ran through.
    std::vector<std::vector<TopoDS_Face>> wall_faces;
    for (std::size_t w = 0; w < walls.size(); ++w) {
      wall_faces.push_back({walls[w].face});
      if (!second) {
        continue;
      }
      Bnd_Box others;
      for (std::size_t i = 0; i < neighbours.size(); ++i) {
        if (wall_of[i] != static_cast<int>(w)) {
          others.Add(box_of(body.face(neighbours[i])));
        }
      }
      std::vector<TopoDS_Face> other_walls;
      for (std::size_t o = 0; o < walls.size(); ++o) {
        if (o != w) {
          other_walls.push_back(walls[o].face);
        }
      }
      const std::vector<gp_Pnt> crossings =
          wall_crossings(body, sources, neighbours, wall_of, static_cast<int>(w), other_walls);
      std::vector<TopoDS_Face> parts = without_seams(walls[w].face, others, crossings);
      if (!parts.empty()) {
        detail::shell_trace("region: wall " + std::to_string(w) + " in " + std::to_string(parts.size()) +
                            " parts with no seam");
        wall_faces.back() = std::move(parts);
      }
    }
    BOPAlgo_MakerVolume maker;
    for (int f : sources) {
      maker.AddArgument(body.face(f));
    }
    for (const std::vector<TopoDS_Face>& faces : wall_faces) {
      for (const TopoDS_Face& face : faces) {
        maker.AddArgument(face);
      }
    }
    for (const TopoDS_Shape& face : targets) {
      maker.AddArgument(face);
    }
    if (cap) {
      maker.AddArgument(*cap);
    }
    maker.SetRunParallel(cells_together);
    maker.SetNonDestructive(true);
    maker.SetAvoidInternalShapes(true);
    maker.SetIntersect(true);
    detail::interruptible([&](const Message_ProgressRange& range) { maker.Perform(range); });
    if (maker.HasErrors()) {
      throw std::runtime_error("the target and the neighboring faces do not close a region");
    }
    division.cells = maker.Shape();
    for (int f : sources) {
      for (const TopoDS_Shape& image : images_in(maker, body.face(f))) {
        division.source_images.Add(image);
      }
    }
    for (const TopoDS_Shape& face : targets) {
      for (const TopoDS_Shape& image : images_in(maker, face)) {
        division.target_images.Add(image);
      }
    }
    if (cap) {
      for (const TopoDS_Shape& image : images_in(maker, *cap)) {
        division.cap_images.Add(image);
      }
    }
    division.wall_images.resize(walls.size());
    for (std::size_t w = 0; w < walls.size(); ++w) {
      for (const TopoDS_Face& face : wall_faces[w]) {
        for (const TopoDS_Shape& image : images_in(maker, face)) {
          division.wall_images[w].Add(image);
        }
      }
    }
    return division;
  };
  Division division = traced("region: space divided", [&] { return divide(false); });
  // The first division lost pieces (mitcad#4427: the line where a pad's side
  // meets the target missing between the pad's other side and the cone, the
  // two-pad frustum's top): pieces of the faces in no cell (less area than
  // the faces), or a cell of a piece that runs on past the target without
  // meeting it.
  if (slab_levels && !(slab_levels->first < 0.0 && slab_levels->second > 0.0)) {
    double faces_area = 0.0;
    for (int f : sources) {
      faces_area += detail::spanned_area_of(body.face(f));
    }
    double pieces_area = 0.0;
    for (int s = 1; s <= division.source_images.Extent(); ++s) {
      pieces_area += detail::spanned_area_of(division.source_images(s));
    }
    bool lost = pieces_area < faces_area * (1.0 - 1.0e-6);
    for (TopExp_Explorer it(division.cells, TopAbs_SOLID); it.More() && !lost; it.Next()) {
      bool meets = false;
      bool holds = false;
      for (TopExp_Explorer f(it.Current(), TopAbs_FACE); f.More(); f.Next()) {
        meets = meets || division.target_images.Contains(f.Current());
        holds = holds || division.source_images.Contains(f.Current());
      }
      lost = holds && !meets && past_target(it.Current(), target.plane, *slab_levels);
    }
    if (lost) {
      detail::shell_trace("region: the division lost pieces of the faces or of the target (faces " +
                          std::to_string(faces_area) + ", pieces " + std::to_string(pieces_area) +
                          " mm2); divided again with the target larger and a plane past it");
      division = traced("region: space divided again", [&] { return divide(true); });
      // With MITCAD_SHELL_TRACE: whether the second division kept every
      // piece of the faces (mitcad#4427: the half ring's flat lost the half
      // of it beyond the wall's first part).
      if (detail::shell_tracing()) {
        double second_area = 0.0;
        for (int s = 1; s <= division.source_images.Extent(); ++s) {
          second_area += face_area(division.source_images(s));
        }
        detail::shell_trace("region: the second division's pieces of the faces, " + std::to_string(second_area) +
                            " of " + std::to_string(faces_area) + " mm2");
      }
    }
  }
  ShapeMap& source_images = division.source_images;
  ShapeMap& target_images = division.target_images;
  std::vector<ShapeMap>& wall_images = division.wall_images;
  // With MITCAD_SHELL_TRACE (mitcad#4427): the walls, the pieces of the
  // faces and every cell, to find the first cell that is not what the
  // geometry gives.
  if (detail::shell_tracing()) {
    for (std::size_t w = 0; w < walls.size(); ++w) {
      const GeomAbs_SurfaceType type = BRepAdaptor_Surface(walls[w].face, false).GetType();
      detail::shell_trace("region: wall " + std::to_string(w) + " (" +
                          (walls[w].names.empty() ? std::string("unnamed") : walls[w].names.front()) +
                          ", surface type " + std::to_string(static_cast<int>(type)) + "), " +
                          std::to_string(wall_images[w].Extent()) + " piece(s), " + box_text(walls[w].face));
    }
    for (int s = 1; s <= source_images.Extent(); ++s) {
      detail::shell_trace("region: piece " + std::to_string(s) + " of the faces, " + box_text(source_images(s)));
    }
    int solids = 0;
    for (TopExp_Explorer it(division.cells, TopAbs_SOLID); it.More(); it.Next()) {
      int on_target = 0;
      int on_walls = 0;
      int on_cap = 0;
      std::string pieces;
      for (TopExp_Explorer f(it.Current(), TopAbs_FACE); f.More(); f.Next()) {
        on_target += target_images.Contains(f.Current()) ? 1 : 0;
        on_cap += division.cap_images.Contains(f.Current()) ? 1 : 0;
        for (const ShapeMap& images : wall_images) {
          on_walls += images.Contains(f.Current()) ? 1 : 0;
        }
        if (const int s = source_images.FindIndex(f.Current()); s > 0) {
          pieces += " " + std::to_string(s);
        }
      }
      detail::shell_trace("region: cell " + std::to_string(++solids) + ": " + std::to_string(on_target) +
                          " face(s) on the target, " + std::to_string(on_cap) + " on the plane past it, " +
                          std::to_string(on_walls) + " on the walls, pieces [" + pieces + " ], " +
                          box_text(it.Current()));
    }
  }

  // The cells between the faces and the target: bounded by both. A cell
  // must be on one side of the body's surface: inside it (removed) or
  // outside (added). A cell on the material side of the faces that
  // reaches past the body's other faces (the target past the far side of
  // a wall) is removed as far as the body goes, which opens the wall
  // (mitcad#2381); one to add would grow the body into itself and does not
  // count.
  struct Cell {
    TopoDS_Shape solid;
    double volume = 0.0;
    double share = 0.0;       // of its volume inside the body
    bool inside = false;
    bool through = false;     // removed, reaching past the other faces
    bool closed = false;      // closed by the walls before the target
    bool thin = false;        // measured by thin_cell_volume
    std::vector<int> sources; // indices into source_images
  };
  std::vector<Cell> cells;
  bool through = false;
  // Only whole cells (mitcad#3852): each kept cell wholly inside the body
  // (removed) or wholly outside it (added), measured to a relative 1e-9,
  // none reaching past the body's other faces and none the faces behind
  // divide.
  const auto require_whole = [](bool whole) {
    if (!whole) {
      throw std::runtime_error("the region the faces sweep does not lie wholly inside or wholly outside the body");
    }
  };
  // The body's faces that took no part in the division, and what tells the
  // side of the body's surface a point is on: made once for all the cells.
  std::vector<std::pair<TopoDS_Face, Bnd_Box>> others;
  std::unique_ptr<BRepClass3d_SolidClassifier> in_body;
  if (cells_together) {
    for (int i = 0; i < body.face_count(); ++i) {
      if (dividing.count(i) == 0) {
        others.emplace_back(body.face(i), box_of(body.face(i)));
      }
    }
  }
  // Which side of the body's surface a cell at the target lies on, by its
  // share inside the body; false for one that passes through the body and
  // does not count.
  const auto placed = [&](Cell& cell) {
    double share = 0.0;
    if (whole_cells) {
      const std::optional<double> inside = volume_inside(body, cell.solid, true);
      require_whole(inside.has_value());
      share = *inside / cell.volume;
    } else {
      std::optional<bool> whole;
      if (cells_together) {
        whole = traced("region: whether a cell lies on one side", [&] {
          if (!in_body) {
            in_body = std::make_unique<BRepClass3d_SolidClassifier>(body.occt());
          }
          return side_of_whole_cell(cell.solid, others, *in_body);
        });
      }
      if (whole) {
        share = *whole ? 1.0 : 0.0;
      } else {
        share = traced("region: a cell's share inside the body", [&] {
          if (!cell.thin && quick_volume_uncertain(cell.solid, cell.volume)) {
            if (const double precise = thin_cell_volume(cell.solid); precise > 0.0) {
              cell.volume = precise;
              cell.thin = true;
            }
          }
          if (cell.thin) {
            // Its part inside the body to the same precision.
            if (const std::optional<double> inside = volume_inside(body, cell.solid, true)) {
              return *inside / cell.volume;
            }
          }
          return inside_share(body, cell.solid, cell.volume);
        });
      }
    }
    cell.share = share;
    if (share > kMixed && share < 1.0 - kMixed) {
      // Through the body's surface elsewhere: the target lies past the
      // body's other faces there.
      if (!traced("region: a cell's side of the faces",
                  [&] { return on_material_side(body, cell.solid, source_images); })) {
        detail::shell_trace("region: a cell at the target passes through the body, share " + std::to_string(share) +
                            ", " + box_text(cell.solid));
        through = true;
        return false;
      }
      cell.through = true;
    }
    cell.inside = cell.through || share >= 0.5;
    if (detail::shell_tracing()) {
      detail::shell_trace("region: a cell at the target of volume " + std::to_string(cell.volume) + ", share " +
                          std::to_string(share) + ", " + std::to_string(cell.sources.size()) + " piece(s), " +
                          box_text(cell.solid));
    }
    return true;
  };
  std::vector<Cell> waiting; // with cells_together, the cells at the target not placed yet
  for (TopExp_Explorer it(division.cells, TopAbs_SOLID); it.More(); it.Next()) {
    Cell cell;
    cell.solid = it.Current();
    bool meets_target = false;
    for (TopExp_Explorer f(cell.solid, TopAbs_FACE); f.More(); f.Next()) {
      meets_target = meets_target || target_images.Contains(f.Current());
      const int s = source_images.FindIndex(f.Current());
      if (s > 0 && std::find(cell.sources.begin(), cell.sources.end(), s) == cell.sources.end()) {
        cell.sources.push_back(s);
      }
    }
    if (cell.sources.empty()) {
      continue;
    }
    // The second division (mitcad#4427): a cell of pieces of the faces that
    // runs on past the target (its piece of the target lost, closed by the
    // plane past it) is split where the target cuts it; its part at the
    // pieces is the cell.
    if (division.second && past_target(cell.solid, target.plane, *slab_levels)) {
      const std::optional<TopoDS_Shape> part =
          split_at_target(cell.solid, target.plane, source_images, target_images, wall_images);
      if (part && between_levels(*part, target.plane, *slab_levels)) {
        detail::shell_trace("region: a cell past the target split at it, " + box_text(*part));
        cell.solid = *part;
        meets_target = true;
      } else {
        detail::shell_trace("region: a cell past the target could not be split at it, " + box_text(cell.solid));
      }
    }
    if (!meets_target) {
      // Closed by the walls before the target (mitcad#4427): planar faces
      // moved along their normal over a surface that narrows that way (a
      // cone frustum's top moved up, a pad near its edge) end where the
      // walls meet; the piece of a face between the pad's sides and the
      // edge vanishes there, and the pad's sides run on to the cone. Such
      // a cell between the faces' level and the target's is swept as the
      // others are, when it lies wholly on one side of the body's surface;
      // any other cell that misses the target is no region of the move.
      // With MITCAD_SHELL_TRACE: why such a cell is left out.
      if (!slab_levels || !between_levels(cell.solid, target.plane, *slab_levels)) {
        if (detail::shell_tracing()) {
          detail::shell_trace(std::string(slab_levels ? "region: a cell short of the target reaches past the faces' "
                                                        "levels "
                                                      : "region: a cell short of the target, the faces not "
                                                        "parallel to it ") +
                              std::to_string(slab_levels ? slab_levels->first : 0.0) + ".." +
                              std::to_string(slab_levels ? slab_levels->second : 0.0) + " from the target, " +
                              std::to_string(cell.sources.size()) + " piece(s), " + box_text(cell.solid));
        }
        continue;
      }
      cell.volume = precise_volume(cell.solid);
      const std::optional<double> inside = cell.volume > 0.0 ? volume_inside(body, cell.solid, true) : std::nullopt;
      if (!inside) {
        detail::shell_trace("region: a cell short of the target of volume " + std::to_string(cell.volume) +
                            " could not be measured against the body");
        continue;
      }
      cell.share = *inside / cell.volume;
      if (detail::shell_tracing()) {
        detail::shell_trace("region: a cell short of the target of volume " + std::to_string(cell.volume) +
                            ", share inside the body " + std::to_string(cell.share) + ", " + box_text(cell.solid));
      }
      if (cell.share > kMixed && cell.share < 1.0 - kMixed) {
        continue;
      }
      cell.closed = true;
      cell.inside = cell.share >= 0.5;
      cells.push_back(cell);
      continue;
    }
    cell.volume = traced("region: a cell's volume",
                         [&] { return whole_cells ? precise_volume(cell.solid) : volume_of(cell.solid); });
    if (!whole_cells && cell.volume < 0.0 && !below_quick_error(cell.solid, -cell.volume)) {
      // Turned inside out for certain (the space round other cells): the
      // precise integration over its large free-form faces, seconds long,
      // would only say so again.
      detail::shell_trace("region: a cell at the target is not a solid's inside, volume " +
                          std::to_string(cell.volume) + ", " + box_text(cell.solid));
      continue;
    }
    // (With `cells_together` a point tells which side a cell is on.)
    if (!whole_cells &&
        (!(cell.volume > 0.0) || (!cells_together && quick_volume_uncertain(cell.solid, cell.volume)))) {
      const double quick = cell.volume;
      cell.volume = traced("region: a thin cell's volume", [&] { return thin_cell_volume(cell.solid); });
      cell.thin = cell.volume > 0.0;
      detail::shell_trace("region: a cell of volume " + std::to_string(quick) + " by the quick integration has " +
                          std::to_string(cell.volume));
    }
    if (!(cell.volume > 0.0)) {
      detail::shell_trace("region: a cell at the target has no volume, " + box_text(cell.solid));
      continue;
    }
    if (cells_together && !whole_cells) {
      waiting.push_back(cell);
    } else if (placed(cell)) {
      cells.push_back(cell);
    }
  }
  // The smaller cells first, and none whose pieces all have a cell already:
  // a piece takes the smallest of its cells that lie wholly on one side of
  // the body's surface (below), so a larger one can no longer be taken
  // (mitcad#6822). The cells keep the division's order.
  if (!waiting.empty()) {
    std::vector<std::size_t> order(waiting.size());
    std::iota(order.begin(), order.end(), std::size_t{0});
    std::stable_sort(order.begin(), order.end(),
                     [&](std::size_t a, std::size_t b) { return waiting[a].volume < waiting[b].volume; });
    std::vector<bool> usable(waiting.size(), false);
    std::set<int> settled; // the pieces that have a cell
    for (const std::size_t c : order) {
      Cell& cell = waiting[c];
      if (std::all_of(cell.sources.begin(), cell.sources.end(), [&](int s) { return settled.count(s) > 0; })) {
        if (detail::shell_tracing()) {
          detail::shell_trace("region: a cell at the target of volume " + std::to_string(cell.volume) +
                              " not placed, its piece(s) have smaller ones, " + box_text(cell.solid));
        }
        continue;
      }
      usable[c] = placed(cell);
      if (usable[c] && !cell.through) {
        settled.insert(cell.sources.begin(), cell.sources.end());
      }
    }
    for (std::size_t c = 0; c < waiting.size(); ++c) {
      if (usable[c]) {
        cells.push_back(waiting[c]);
      }
    }
  }
  // A face piece between the target on both sides moves to the nearer
  // one: of two cells at a piece, the smaller; through the body only when
  // no cell on either side stays within it; a cell the walls close before
  // the target only for a piece that has no cell at the target.
  std::vector<bool> kept(cells.size(), false);
  const auto tier = [](const Cell& cell) { return cell.closed ? 2 : cell.through ? 1 : 0; };
  for (int s = 1; s <= source_images.Extent(); ++s) {
    int best = -1;
    for (const int rank : {0, 1, 2}) {
      for (std::size_t c = 0; c < cells.size(); ++c) {
        const auto& own = cells[c].sources;
        if (tier(cells[c]) == rank && std::find(own.begin(), own.end(), s) != own.end() &&
            (best < 0 || cells[c].volume < cells[static_cast<std::size_t>(best)].volume)) {
          best = static_cast<int>(c);
        }
      }
      if (best >= 0) {
        break;
      }
    }
    if (best >= 0) {
      kept[static_cast<std::size_t>(best)] = true;
    } else {
      detail::shell_trace("region: a piece of the faces has no cell, " + box_text(source_images(s)));
    }
  }
  if (whole_cells) {
    require_whole(!through);
    for (std::size_t c = 0; c < cells.size(); ++c) {
      if (kept[c]) {
        require_whole(!cells[c].through &&
                      (cells[c].inside ? cells[c].share >= 1.0 - kWholeCell : cells[c].share <= kWholeCell));
      }
    }
  }

  // Faces moved into the material end where the feature they bound runs
  // into the faces it stands on (mitcad#2742, GitHub mitcad/Mitcad#817): a
  // rib's end moved past the curved wall the rib joins takes the rib up to
  // that wall, and the wall and the base stay whole. The cells to remove
  // lose their pieces past those faces (trimmed_behind).
  ShapeMap behind_images;
  std::vector<NameList> behind_names;
  if (trim_behind) {
    std::vector<TopoDS_Face> skip;
    for (const Wall& wall : walls) {
      skip.push_back(wall.face);
    }
    for (const TopoDS_Shape& face : target_faces) {
      skip.push_back(TopoDS::Face(face));
    }
    for (int f : sources) {
      skip.push_back(body.face(f));
    }
    const std::vector<Behind> behind = faces_behind(body, sources, neighbours, wall_of, skip);
    for (std::size_t c = 0; c < cells.size() && !behind.empty(); ++c) {
      if (kept[c] && cells[c].inside) {
        const TopoDS_Shape whole = cells[c].solid;
        cells[c].solid = trimmed_behind(cells[c].solid, behind, source_images, target_images, wall_images,
                                        behind_images, behind_names);
        if (whole_cells) {
          require_whole(cells[c].solid.IsSame(whole));
        }
      }
    }
  }

  // The cells with names: the target's pieces `name`, the walls their
  // neighbour's names, the faces' pieces none, the pieces on a face behind
  // that face's names.
  std::vector<ShapePtr> added;
  std::vector<ShapePtr> removed;
  for (std::size_t c = 0; c < cells.size(); ++c) {
    if (!kept[c]) {
      continue;
    }
    std::vector<Shape::NamedFace> named;
    for (TopExp_Explorer f(cells[c].solid, TopAbs_FACE); f.More(); f.Next()) {
      if (target_images.Contains(f.Current())) {
        named.push_back({f.Current(), {name}});
        continue;
      }
      if (const int b = behind_images.FindIndex(f.Current()); b > 0) {
        named.push_back({f.Current(), behind_names[static_cast<std::size_t>(b - 1)]});
        continue;
      }
      for (std::size_t w = 0; name_walls && w < walls.size(); ++w) {
        if (wall_images[w].Contains(f.Current())) {
          named.push_back({f.Current(), walls[w].names});
          break;
        }
      }
    }
    const ShapePtr cell = std::make_shared<Shape>(cells[c].solid, named);
    (cells[c].inside ? removed : added).push_back(cell);
    trace_validity(std::string("the cell to ") + (cells[c].inside ? "remove " : "add ") + box_text(cells[c].solid),
                   cells[c].solid);
  }
  if (added.empty() && removed.empty()) {
    if (through) {
      throw std::runtime_error("the target passes beyond the other faces of the body");
    }
    throw NoRegion("the target does not meet the body where the faces are");
  }
  if (cells_together) {
    for (std::vector<ShapePtr>* side : {&added, &removed}) {
      const std::size_t before = side->size();
      *side = cells_face_to_face(*side);
      if (before > 0) {
        detail::shell_trace("region: " + std::to_string(before) + " cell(s) to " +
                            (side == &added ? "add" : "remove") + " in " + std::to_string(side->size()) + " solid(s)");
      }
      for (const ShapePtr& cell : *side) {
        trace_validity(std::string("the cells face to face to ") + (side == &added ? "add " : "remove ") +
                           box_text(cell->occt()),
                       cell->occt());
      }
    }
  }

  ShapePtr result = traced("region: the body on the continued surfaces", [&] {
    return moves.empty() ? std::make_shared<Shape>(body) : on_surfaces(body, moves);
  });
  trace_validity("the body before the cells", result->occt());
  // The cells added and removed, the coincident faces merged after each
  // boolean (SimplifyResult). Where the merge breaks the body, the booleans
  // are made again without it, and the faces on one plane, cylinder, cone,
  // sphere or torus are joined afterwards (join_same_surfaces, as boolean()
  // does where the merge breaks a result; mitcad#4427: the half ring's
  // cells lie on copies of the ring's surface, each half of the ring a copy
  // of its own (without_seams); OCCT's merge joined the ring's half above
  // the flat with the cells' strips below it into faces that shared the
  // ring's equators and seam three and four times, an invalid shell). The
  // second result is taken where it is valid. A result with no solid left
  // is broken too, though the checker finds nothing wrong in an empty
  // compound (mitcad#7003: a barrel drafted from its widest circle, whose
  // drafted face takes a thin ring off the side beside the line and adds
  // one further on, came out empty).
  const auto sound = [](const ShapePtr& made) {
    return solid_count(made->occt()) > 0 && !check_finding(made->occt());
  };
  const auto with_cells = [&](const ShapePtr& start, bool merge) {
    ShapePtr made = start;
    const std::string how = merge ? "" : " without the merge";
    if (!added.empty()) {
      made = apply(BRepAlgoAPI_Fuse(), *made, added, "the body could not be joined with the region up to the target",
                   merge, cells_together);
      trace_validity("the body with the cells added" + how, made->occt());
    }
    if (!removed.empty()) {
      made = apply(BRepAlgoAPI_Cut(), *made, removed, "the body could not be joined with the region up to the target",
                   merge, cells_together);
      trace_validity("the body with the cells removed" + how, made->occt());
    }
    if (!merge) {
      // The faces joined where that keeps the body valid; else they stay
      // as the booleans left them (the same geometry, in more faces).
      const ShapePtr joined = join_same_surfaces(made);
      trace_validity("the body with its faces on one surface joined", joined->occt());
      if (sound(joined) || !sound(made)) {
        made = joined;
      }
    }
    return made;
  };
  // The body bounded by faces there already are (mitcad#7198): its own faces
  // but the replaced ones, and in their place the cells' pieces of the target
  // and of the walls. Used where the booleans with the cells fail: a cell a
  // few hundredths of a millimetre thick beside the parting line of a
  // free-form side, whose two faces leave the line 5 degrees apart, made them
  // take the whole body for the part inside the cell, so that the cut left
  // nothing. The division has every edge between these faces, so nothing
  // is intersected and no point is looked for inside the thin cell. Only for
  // a body of one solid, every piece of the faces in a cell, and the cells to
  // remove between the faces and the target alone (one at a neighbour would
  // take a part of the neighbour too). The volume of what is made must be the
  // body's with the cells added and removed; null where anything of this
  // does not hold.
  const auto bounded = [&]() -> ShapePtr {
    if (solid_count(body.occt()) != 1) {
      return nullptr;
    }
    std::vector<Shape::NamedFace> outline;
    for (int i = 0; i < body.face_count(); ++i) {
      if (sources.count(i) == 0) {
        outline.push_back({body.face(i), body.face_names(i)});
      }
    }
    std::set<int> covered;
    ShapeMap taken;
    double change = 0.0;
    double size = 0.0;
    for (std::size_t c = 0; c < cells.size(); ++c) {
      if (!kept[c]) {
        continue;
      }
      const Cell& cell = cells[c];
      if (cell.through || cell.closed) {
        return nullptr;
      }
      covered.insert(cell.sources.begin(), cell.sources.end());
      for (TopExp_Explorer f(cell.solid, TopAbs_FACE); f.More(); f.Next()) {
        if (source_images.Contains(f.Current())) {
          continue;
        }
        if (taken.Contains(f.Current())) {
          return nullptr; // between two cells
        }
        taken.Add(f.Current());
        if (target_images.Contains(f.Current())) {
          outline.push_back({f.Current(), {name}});
          continue;
        }
        if (cell.inside) {
          return nullptr;
        }
        NameList names;
        for (std::size_t w = 0; name_walls && w < walls.size() && names.empty(); ++w) {
          if (wall_images[w].Contains(f.Current())) {
            names = walls[w].names;
          }
        }
        outline.push_back({f.Current(), names});
      }
      const double volume = cell.thin ? cell.volume : thin_cell_volume(cell.solid);
      change += cell.inside ? -volume : volume;
      size += volume;
    }
    if (static_cast<int>(covered.size()) != source_images.Extent()) {
      return nullptr;
    }
    const ShapePtr made = bounded_by(outline);
    if (!made) {
      return nullptr;
    }
    trace_validity("the body bounded by the cells' faces", made->occt());
    const double expected = precise_volume(body.occt()) + change;
    const double volume = precise_volume(made->occt());
    detail::shell_trace("region: the body bounded by the cells' faces has " + std::to_string(volume) +
                        " mm3, with the cells it is " + std::to_string(expected));
    return std::abs(volume - expected) <= kBoundedVolume * size ? made : nullptr;
  };
  {
    const ShapePtr start = result;
    const auto valid = [&](const ShapePtr& made) {
      return traced("region: the result's check", [&] { return sound(made); });
    };
    const auto bounded_result = [&]() -> ShapePtr {
      try {
        const ShapePtr made = traced("region: the body bounded by the cells' faces", bounded);
        return made && valid(made) ? made : nullptr;
      } catch (const Cancelled&) {
        throw;
      } catch (const std::bad_alloc&) {
        throw;
      } catch (const Standard_OutOfMemory&) {
        throw;
      } catch (const Standard_Failure& failure) {
        detail::shell_trace(std::string("region: the body bounded by the cells' faces failed: ") + failure.what());
      } catch (const std::exception& error) {
        detail::shell_trace(std::string("region: the body bounded by the cells' faces failed: ") + error.what());
      }
      return nullptr;
    };
    // A cell whose boolean with the body gave far more than the cell has:
    // the booleans below would read the body the same way.
    bool misread = false;
    for (std::size_t c = 0; c < cells.size(); ++c) {
      misread = misread || (kept[c] && cells[c].thin && cells[c].share > kMisreadShare);
    }
    const ShapePtr first = misread ? bounded_result() : nullptr;
    result = first ? first : with_cells(start, true);
    if (!first && !valid(result)) {
      try {
        const ShapePtr again =
            traced("region: the cells again without the merge", [&] { return with_cells(start, false); });
        if (valid(again)) {
          result = again;
        }
      } catch (const Cancelled&) {
        throw;
      } catch (const std::bad_alloc&) {
        throw;
      } catch (const std::exception& error) {
        detail::shell_trace(std::string("region: the cells without the merge failed: ") + error.what());
      }
      if (!misread && !sound(result)) {
        if (const ShapePtr made = bounded_result()) {
          result = made;
        }
      }
    }
  }
  // The faces already on the target take the target's name in place of
  // theirs (a face they merged with keeps its own names beside it).
  const auto was_on_target = [&](const std::string& n) {
    return std::any_of(on_target_faces.begin(), on_target_faces.end(), [&](int f) {
      const NameList& old = body.face_names(f);
      return std::any_of(old.begin(), old.end(), [&](const std::string& o) { return name_matches(n, o); });
    });
  };
  FaceNamer namer(result->occt());
  for (int i = 0; i < result->face_count(); ++i) {
    NameList names;
    for (const std::string& n : result->face_names(i)) {
      const std::string& kept_name = !on_target_faces.empty() && was_on_target(n) ? name : n;
      if (on_target_faces.empty() || std::find(names.begin(), names.end(), kept_name) == names.end()) {
        names.push_back(kept_name);
      }
    }
    for (const std::string& n : names) {
      namer.add(result->face(i), n);
    }
  }
  namer.finish();
  result = namer.shape();

  for (int f : sources) {
    for (const std::string& old : body.face_names(f)) {
      for (int i = 0; i < result->face_count(); ++i) {
        if (face_matches(result->face_names(i), old)) {
          if (detail::shell_tracing()) {
            detail::shell_trace("region: a part of " + old + " stays, area " +
                                std::to_string(face_area(result->face(i))) + " mm2, " + box_text(result->face(i)));
          }
          const std::string why = " could not be replaced: the target does not reach all of it";
          throw std::runtime_error(face_error(old, "a face" + why, "face " + old + why));
        }
      }
    }
  }
  if (solid_count(result->occt()) > std::max(1, solid_count(body.occt()))) {
    throw std::runtime_error("the target splits the body");
  }
  if (solid_count(result->occt()) == 0) {
    throw WholeBodyRemoved("the target removes the whole body");
  }
  return result;
}

// Planar faces moved along their normal across the body's other faces
// (mitcad#2548; replace.hpp).

namespace {

// How far two face normals may turn apart and still be one direction
// (radians).
constexpr double kParallel = 1.0e-9;

// A point inside the face (none for a face too thin to hold one).
std::optional<gp_Pnt> inner_point(const TopoDS_Face& face) {
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
  const BRepAdaptor_Surface surface(face);
  for (const int cells : {3, 8, 24}) {
    for (int a = 0; a < cells; ++a) {
      for (int b = 0; b < cells; ++b) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / cells, v0 + (v1 - v0) * (b + 0.5) / cells);
        if (inside.Perform(uv) == TopAbs_IN) {
          return surface.Value(uv.X(), uv.Y());
        }
      }
    }
  }
  return std::nullopt;
}

// The moved faces (indices into the body) a face of the result on their
// new plane comes from: those that hold a point inside it moved back by
// `motion`; all of them when none does (a face the moved ones joined
// another coplanar face in, whose sampled point lies on that face's part).
std::vector<int> moved_sources(const Shape& body, const std::vector<int>& faces, const TopoDS_Face& image,
                               const gp_Vec& motion) {
  if (faces.size() == 1) {
    return faces;
  }
  std::vector<int> found;
  if (const std::optional<gp_Pnt> point = inner_point(image)) {
    const gp_Pnt back = point->Translated(-motion);
    for (int f : faces) {
      BRepClass_FaceClassifier classifier;
      classifier.Perform(body.face(f), back, kPlanarLevel);
      if (classifier.State() == TopAbs_IN || classifier.State() == TopAbs_ON) {
        found.push_back(f);
      }
    }
  }
  return found.empty() ? faces : found;
}

} // namespace

std::optional<gp_Pln> movable_plane(const Shape& body, const std::vector<int>& faces, const gp_Vec& motion) {
  if (faces.empty() || motion.Magnitude() <= Precision::Confusion()) {
    return std::nullopt;
  }
  const std::optional<gp_Pln> first = face_plane(body.face(faces.front()));
  if (!first) {
    return std::nullopt;
  }
  const gp_Dir normal = first->Axis().Direction();
  if (!normal.IsParallel(gp_Dir(motion), kParallel)) {
    return std::nullopt;
  }
  for (int f : faces) {
    const std::optional<gp_Pln> plane = face_plane(body.face(f));
    if (!plane || normal.Angle(plane->Axis().Direction()) > kParallel ||
        first->Distance(plane->Location()) > kPlanarLevel) {
      return std::nullopt;
    }
  }
  return first;
}

std::optional<gp_Vec> landing_motion(const Shape& body, const std::vector<int>& faces, const gp_Pln& plane,
                                     const gp_Vec& motion) {
  const gp_Pln moved = plane.Translated(motion);
  const gp_Dir normal = moved.Axis().Direction();
  std::optional<double> shift;
  double gap = kPlanarLevel;
  for (int i = 0; i < body.face_count(); ++i) {
    if (std::find(faces.begin(), faces.end(), i) != faces.end()) {
      continue;
    }
    const std::optional<gp_Pln> other = face_plane(body.face(i));
    if (!other || !normal.IsParallel(other->Axis().Direction(), kParallel)) {
      continue;
    }
    // The other plane's level along the normal, from the moved plane.
    const double along = gp_Vec(moved.Location(), other->Location()).Dot(gp_Vec(normal));
    if (std::abs(along) <= gap) {
      gap = std::abs(along);
      shift = along;
    }
  }
  if (!shift) {
    return std::nullopt;
  }
  const gp_Vec landed = motion + gp_Vec(normal) * *shift;
  // (A motion shorter than the tolerance onto a level next to the faces'
  // own moves them as given, landing nowhere.)
  if (!(landed.Magnitude() > Precision::Confusion())) {
    return std::nullopt;
  }
  return landed;
}

ShapePtr move_planar_faces(const Shape& body, const std::vector<int>& faces, const gp_Pln& plane,
                           const gp_Vec& motion, const std::string& feature, bool whole_region) {
  if (faces.empty()) {
    throw std::invalid_argument("there are no faces to move");
  }
  const std::string first = primary_name(body, faces.front());
  // The faces' new place under a name of its own until it gets theirs.
  const std::string moved = face_name(feature, "moved", first);
  const ShapePtr slab = replace_by_slab(body, faces, Tool::of_plane(plane.Translated(motion)), moved, false, true,
                                         whole_region);
  FaceNamer namer(slab->occt());
  for (int i = 0; i < slab->face_count(); ++i) {
    const TopoDS_Face& face = slab->face(i);
    const NameList& names = slab->face_names(i);
    if (names.empty()) {
      // A face of the region that continues no face of the body.
      namer.add(face, face_name(feature, "step", first));
      continue;
    }
    NameList kept;
    bool on_new_place = false;
    for (const std::string& name : names) {
      if (name_matches(name, moved)) {
        on_new_place = true;
      } else {
        kept.push_back(name);
      }
    }
    if (on_new_place) {
      for (int f : moved_sources(body, faces, face, motion)) {
        for (const std::string& name : body.face_names(f)) {
          if (std::find(kept.begin(), kept.end(), name) == kept.end()) {
            kept.push_back(name);
          }
        }
      }
    }
    namer.add(face, kept, -1);
  }
  namer.finish();
  ShapePtr result = namer.shape();
  require_valid(result->occt(), "moving the faces");
  return result;
}

// A feature's faces moved rigidly as a whole (mitcad#2632; replace.hpp).

namespace {

// Below this share of the body's volume a region counts as none: what a
// boolean operation leaves where the two shapes only touch.
constexpr double kNoVolume = 1.0e-9;

// The shape moved by `motion` (a copy), its faces' names carried.
ShapePtr moved_by(const Shape& shape, const gp_Trsf& motion) {
  BRepBuilderAPI_Transform transform(shape.occt(), motion, true);
  if (!transform.IsDone()) {
    throw std::runtime_error("the moved faces could not be moved");
  }
  FaceNamer namer(transform.Shape());
  namer.carry(transform, shape);
  return namer.shape();
}

// (Defined with the regions the moved faces enclose, below.)
bool whole_on(const TopoDS_Face& face, const TopoDS_Face& other);

// The shells of the shape beyond one per solid: the hollows closed inside
// its solids.
int hollow_count(const TopoDS_Shape& shape) {
  int shells = 0;
  for (TopExp_Explorer it(shape, TopAbs_SHELL); it.More(); it.Next()) {
    ++shells;
  }
  return shells - solid_count(shape);
}

// (Defined with the faces moved through the regions they enclose, below.)
std::optional<std::pair<gp_Pnt, gp_Vec>> outward_at(const Shape& body, const TopoDS_Face& face);

// The sides of the box `space` the shape comes within `gap` of: bits 0 and
// 1 its low and high x, 2 and 3 its low and high y, 4 and 5 its low and
// high z.
int far_sides(const TopoDS_Shape& shape, const Bnd_Box& space, double gap) {
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  space.Get(x0, y0, z0, x1, y1, z1);
  double a0 = 0, b0 = 0, c0 = 0, a1 = 0, b1 = 0, c1 = 0;
  box_of(shape).Get(a0, b0, c0, a1, b1, c1);
  return (a0 < x0 + gap ? 1 : 0) | (a1 > x1 - gap ? 2 : 0) | (b0 < y0 + gap ? 4 : 0) | (b1 > y1 - gap ? 8 : 0) |
         (c0 < z0 + gap ? 16 : 0) | (c1 > z1 - gap ? 32 : 0);
}

// True when a piece of the cells that hold the part, run on past the body
// (mitcad#5934), is a column the part's named faces bound: it does not span
// the space from one side to the other, and no point just outside one of
// those faces lies in it. A rounded foot's faces, continued past their
// edges, flare out with the face the rounding met; the cell that holds the
// rounding is then open to the space around the part (beside its walls,
// all round it) and bounds no column.
bool bounded_as_column(const Shape& part, const TopoDS_Shape& piece, int sides) {
  if ((sides & 3) == 3 || (sides & 12) == 12 || (sides & 48) == 48) {
    return false;
  }
  for (int i = 0; i < part.face_count(); ++i) {
    if (part.face_names(i).empty()) {
      continue;
    }
    const std::optional<std::pair<gp_Pnt, gp_Vec>> out = outward_at(part, part.face(i));
    if (!out) {
      continue;
    }
    BRepClass3d_SolidClassifier beside(piece, out->first.Translated(out->second * 1.0e-3), Precision::Confusion());
    if (beside.State() == TopAbs_IN) {
      return false;
    }
  }
  return true;
}

// True when a named face of the part lies on a surface other than a plane,
// a cylinder or a cone: a rounding or a blend.
bool has_rounded_faces(const Shape& part) {
  for (int i = 0; i < part.face_count(); ++i) {
    if (part.face_names(i).empty()) {
      continue;
    }
    const GeomAbs_SurfaceType type = BRepAdaptor_Surface(part.face(i)).GetType();
    if (type != GeomAbs_Plane && type != GeomAbs_Cylinder && type != GeomAbs_Cone) {
      return true;
    }
  }
  return false;
}

// A piece of a boss's column that runs on past the body where the
// continued walls meet the body over part of the foot only (mitcad#5934: a
// boss moved partly over the body's edge), ended where they meet it, as
// an extrusion up to the next face ends there: the faces of the body the
// piece lies on, each continued along its surface (`extended`) where that
// does not cut through the part, divide the piece; the cells that hold the
// part are the column down to those faces, its part past the body's edge
// ended on their continuation (the overhang's underside). `walls` are the
// part's named faces continued. None where the piece lies on no face of
// the body (the walls meet no face of it) or where the cells that hold the
// part still run on past it.
std::optional<TopoDS_Shape> ended_at_body(const Shape& material, const Shape& part, const TopoDS_Shape& piece,
                                          const std::vector<TopoDS_Face>& walls, const Bnd_Box& space,
                                          double gap, double none) {
  // The body's faces the piece lies on, each surface once.
  std::vector<Bnd_Box> boxes;
  boxes.reserve(static_cast<std::size_t>(std::max(0, material.face_count())));
  for (int i = 0; i < material.face_count(); ++i) {
    boxes.push_back(box_of(material.face(i)));
  }
  std::vector<TopoDS_Face> met;
  for (TopExp_Explorer f(piece, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    if (std::any_of(walls.begin(), walls.end(), [&](const TopoDS_Face& wall) { return whole_on(face, wall); })) {
      continue;
    }
    Bnd_Box near = box_of(face);
    near.Enlarge(Precision::Confusion());
    for (int i = 0; i < material.face_count(); ++i) {
      const TopoDS_Face& other = material.face(i);
      if (near.IsOut(boxes[static_cast<std::size_t>(i)]) || !whole_on(face, other)) {
        continue;
      }
      if (std::none_of(met.begin(), met.end(), [&](const TopoDS_Face& m) { return whole_on(other, m); })) {
        met.push_back(other);
      }
    }
  }

  // Continued, those that leave the part whole.
  NCollection_List<TopoDS_Shape> floors;
  for (const TopoDS_Face& face : met) {
    const TopoDS_Face sheet = extended(face, space);
    BRepAlgoAPI_Splitter across;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(part.occt());
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(sheet);
    across.SetArguments(arguments);
    across.SetTools(tools);
    across.SetNonDestructive(true);
    across.SetRunParallel(false);
    detail::build(across);
    if (!across.IsDone() || across.HasErrors()) {
      continue;
    }
    int sides = 0;
    for (TopExp_Explorer s(across.Shape(), TopAbs_SOLID); s.More(); s.Next()) {
      if (std::abs(volume_of(s.Current())) > none) {
        ++sides;
      }
    }
    if (sides <= 1) {
      floors.Append(sheet);
    }
  }
  if (floors.IsEmpty()) {
    detail::shell_trace("feature: the continued walls meet no face of the body " + box_text(piece));
    return std::nullopt;
  }

  BRepAlgoAPI_Splitter splitter;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(piece);
  splitter.SetArguments(arguments);
  splitter.SetTools(floors);
  splitter.SetNonDestructive(true);
  splitter.SetRunParallel(false);
  detail::build(splitter);
  if (!splitter.IsDone() || splitter.HasErrors()) {
    return std::nullopt;
  }
  BRep_Builder builder;
  TopoDS_Compound ended;
  builder.MakeCompound(ended);
  bool holds = false;
  for (TopExp_Explorer it(splitter.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
    const std::optional<double> shared = shared_volume(part, it.Current());
    if (!shared) {
      return std::nullopt;
    }
    if (!(*shared > none)) {
      continue;
    }
    if (far_sides(it.Current(), space, gap) != 0) {
      detail::shell_trace("feature: the continued walls run on past the body " + box_text(it.Current()));
      return std::nullopt;
    }
    builder.Add(ended, it.Current());
    holds = true;
  }
  if (!holds) {
    return std::nullopt;
  }
  detail::shell_trace("feature: ended where the continued walls meet the body " + box_text(ended));
  return TopoDS_Shape(ended);
}

// The moved part of a feature continued along its own faces' surfaces up
// to the body, as an extrusion up to the next face ends there (mitcad#5887,
// GitHub mitcad/Mitcad#1833): a boss moved whole off the concave face it
// stood on over the flat beside it, which lies lower, so that its foot no
// longer touches the body; a pocket moved where the surface lies higher, so
// that its opening would end inside the material. `part` is the moved
// region (a boss as `added`, a pocket's hollow as `removed`), its own faces
// named; `material` the body it joins (`adds`) or is cut from. The part's
// named faces, each continued along its surface (`extended`), divide the
// space around the body and the part; the cells the part fills make a
// column that runs on past the part's foot (a pocket's opening). Of a
// boss's column, the pieces outside the body that hold the part reach from
// it down to the body; of a pocket's, the pieces inside the body that hold
// the part reach from it up to the body's surface. A boss's piece that runs
// on past the body, its walls meeting the body over part of the foot only
// (moved partly over the body's edge), is ended where they meet it
// (ended_at_body, mitcad#5934). Their faces on the surface of a named face
// of the part carry its names. Null where the faces cannot divide the
// space, where the part fills no cell or where a boss's piece is no column
// its faces bound (`open` then set: a rounded foot, whose faces flare out
// past their edges), and where a boss's piece runs on past the body and its
// continued walls meet no face of it (a boss moved wholly off it).
ShapePtr continued_to_body(const Shape& material, const Shape& part, bool adds, double none, bool& open) {
  open = false;
  Bnd_Box around = box_of(material.occt());
  around.Add(box_of(part.occt()));
  if (around.IsVoid()) {
    return nullptr;
  }
  const double margin = 0.25 * std::max(1.0, diagonal(around));
  Bnd_Box space = around;
  space.Enlarge(margin);
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  space.Get(x0, y0, z0, x1, y1, z1);

  // The part's named faces by their surfaces, continued.
  std::vector<std::pair<TopoDS_Face, NameList>> sheets;
  for (int i = 0; i < part.face_count(); ++i) {
    const NameList& names = part.face_names(i);
    if (names.empty()) {
      continue;
    }
    const TopoDS_Face& face = part.face(i);
    auto sheet = std::find_if(sheets.begin(), sheets.end(),
                              [&](const std::pair<TopoDS_Face, NameList>& s) { return whole_on(face, s.first); });
    if (sheet == sheets.end()) {
      sheets.push_back({extended(face, space), {}});
      sheet = sheets.end() - 1;
    }
    for (const std::string& name : names) {
      if (std::find(sheet->second.begin(), sheet->second.end(), name) == sheet->second.end()) {
        sheet->second.push_back(name);
      }
    }
  }
  if (sheets.empty()) {
    return nullptr;
  }

  // The space they divide: the cells the part fills.
  BRep_Builder builder;
  TopoDS_Compound column;
  builder.MakeCompound(column);
  {
    const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0), gp_Pnt(x1, y1, z1)).Shape();
    BRepAlgoAPI_Splitter splitter;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(box);
    NCollection_List<TopoDS_Shape> tools;
    for (const auto& sheet : sheets) {
      tools.Append(sheet.first);
    }
    splitter.SetArguments(arguments);
    splitter.SetTools(tools);
    splitter.SetNonDestructive(true);
    splitter.SetRunParallel(false);
    detail::build(splitter);
    if (!splitter.IsDone() || splitter.HasErrors()) {
      open = true;
      return nullptr;
    }
    bool fills = false;
    for (TopExp_Explorer it(splitter.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
      const std::optional<double> shared = shared_volume(part, it.Current());
      if (!shared) {
        return nullptr;
      }
      if (*shared > none) {
        builder.Add(column, it.Current());
        fills = true;
      }
    }
    if (!fills) {
      open = true;
      return nullptr;
    }
  }

  // The column outside the body (a boss) or inside it (a pocket).
  TopoDS_Shape pieces;
  {
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(column);
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(material.occt());
    const auto run = [&](BRepAlgoAPI_BooleanOperation& operation) {
      operation.SetArguments(arguments);
      operation.SetTools(tools);
      operation.SetNonDestructive(true);
      operation.SetRunParallel(false);
      detail::build(operation);
      if (!operation.IsDone() || operation.HasErrors()) {
        return false;
      }
      pieces = operation.Shape();
      return true;
    };
    BRepAlgoAPI_Cut outside;
    BRepAlgoAPI_Common inside;
    if (!(adds ? run(outside) : run(inside))) {
      return nullptr;
    }
  }

  // The pieces that hold the part; a boss's that reaches the far side of
  // the space runs on past the body: ended where its walls meet the body.
  const double edge_gap = 0.5 * margin;
  std::vector<TopoDS_Face> walls;
  walls.reserve(sheets.size());
  for (const auto& sheet : sheets) {
    walls.push_back(sheet.first);
  }
  std::vector<TopoDS_Shape> holding;
  for (TopExp_Explorer it(pieces, TopAbs_SOLID); it.More(); it.Next()) {
    const TopoDS_Shape& piece = it.Current();
    const std::optional<double> shared = shared_volume(part, piece);
    if (!shared) {
      return nullptr;
    }
    if (!(*shared > none)) {
      continue;
    }
    const int sides = adds ? far_sides(piece, space, edge_gap) : 0;
    if (sides != 0) {
      if (!bounded_as_column(part, piece, sides)) {
        detail::shell_trace("feature: the continued faces bound no column " + box_text(piece));
        open = true;
        return nullptr;
      }
      const std::optional<TopoDS_Shape> ended = ended_at_body(material, part, piece, walls, space, edge_gap, none);
      if (!ended) {
        return nullptr;
      }
      for (TopExp_Explorer s(*ended, TopAbs_SOLID); s.More(); s.Next()) {
        holding.push_back(s.Current());
      }
      continue;
    }
    holding.push_back(piece);
  }
  TopoDS_Compound kept;
  builder.MakeCompound(kept);
  std::vector<Shape::NamedFace> named;
  bool holds = false;
  for (const TopoDS_Shape& piece : holding) {
    builder.Add(kept, piece);
    holds = true;
    for (TopExp_Explorer f(piece, TopAbs_FACE); f.More(); f.Next()) {
      NameList names;
      for (const auto& sheet : sheets) {
        if (!whole_on(TopoDS::Face(f.Current()), sheet.first)) {
          continue;
        }
        for (const std::string& name : sheet.second) {
          if (std::find(names.begin(), names.end(), name) == names.end()) {
            names.push_back(name);
          }
        }
      }
      if (!names.empty()) {
        named.push_back({f.Current(), names});
      }
    }
  }
  if (!holds) {
    return nullptr;
  }
  detail::shell_trace("feature: continued to the body " + box_text(kept));
  return std::make_shared<Shape>(kept, named);
}

// A floating boss's roundings (mitcad#5941). The surfaces of a rounding,
// continued past its edges, do not bound the column down to the body: a
// rounded foot's torus or blend flares out with the face it met, a rounded
// straight edge's cylinder runs as a tube across the whole space. The
// column is built from the boss without its roundings; the rounding of the
// foot is made again where the continued walls meet the body.

// Faces that meet at an angle below this are tangent (3 degrees).
constexpr double kTangent = 0.99863;
// A rounding's normal turns through at least this angle from one face it
// meets to the other (10 degrees); a wall between a rounded top and a
// rounded foot (the cylinder of a round boss) does not turn going down.
constexpr double kRoundingTurn = 10.0 * kTwoPi / 360.0;

// The normal of the face's surface at its point nearest `at`, as the
// surface runs (not turned with the face's orientation).
std::optional<gp_Dir> surface_normal(const TopoDS_Face& face, const gp_Pnt& at) {
  GeomAPI_ProjectPointOnSurf projection(at, BRep_Tool::Surface(face));
  if (projection.NbPoints() == 0) {
    return std::nullopt;
  }
  double u = 0.0;
  double v = 0.0;
  projection.LowerDistanceParameters(u, v);
  const BRepAdaptor_Surface surface(face, false);
  BRepLProp_SLProps props(surface, u, v, 1, 1.0e-9);
  if (!props.IsNormalDefined()) {
    return std::nullopt;
  }
  return props.Normal();
}

// The middle of the edge; none for a degenerated edge.
std::optional<gp_Pnt> edge_middle(const TopoDS_Edge& edge) {
  if (BRep_Tool::Degenerated(edge)) {
    return std::nullopt;
  }
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

// True when the two faces meet tangentially along the edge (at its middle).
bool tangent_along(const TopoDS_Edge& edge, const TopoDS_Face& a, const TopoDS_Face& b) {
  const std::optional<gp_Pnt> middle = edge_middle(edge);
  if (!middle) {
    return false;
  }
  const std::optional<gp_Dir> na = surface_normal(a, *middle);
  const std::optional<gp_Dir> nb = surface_normal(b, *middle);
  return na && nb && std::abs(na->Dot(*nb)) > kTangent;
}

// The angle the face's normal turns through from the middle of the edge
// `from` to the nearest point of the edge `to`, both edges of the face.
std::optional<double> turn_across(const TopoDS_Face& face, const TopoDS_Edge& from, const TopoDS_Edge& to) {
  const std::optional<gp_Pnt> start = edge_middle(from);
  if (!start || BRep_Tool::Degenerated(to)) {
    return std::nullopt;
  }
  const BRepAdaptor_Curve curve(to);
  constexpr int kSamples = 64;
  gp_Pnt nearest = curve.Value(curve.FirstParameter());
  for (int i = 1; i <= kSamples; ++i) {
    const gp_Pnt p = curve.Value(curve.FirstParameter() +
                                 (curve.LastParameter() - curve.FirstParameter()) * i / kSamples);
    if (p.SquareDistance(*start) < nearest.SquareDistance(*start)) {
      nearest = p;
    }
  }
  const std::optional<gp_Dir> a = surface_normal(face, *start);
  const std::optional<gp_Dir> b = surface_normal(face, nearest);
  if (!a || !b) {
    return std::nullopt;
  }
  return a->Angle(*b);
}

// The radius of a rounding read from its face: a cylinder's radius, a
// torus's tube radius, a sphere's radius; on a blend, the radius of its
// cross-section, the smaller radius of curvature (the median of a few
// points of the face).
std::optional<double> rounding_radius(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face);
  switch (surface.GetType()) {
  case GeomAbs_Cylinder:
    return surface.Cylinder().Radius();
  case GeomAbs_Torus:
    return surface.Torus().MinorRadius();
  case GeomAbs_Sphere:
    return surface.Sphere().Radius();
  default:
    break;
  }
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  std::vector<double> radii;
  for (const double s : {0.25, 0.5, 0.75}) {
    for (const double t : {0.25, 0.5, 0.75}) {
      BRepLProp_SLProps props(surface, u0 + (u1 - u0) * s, v0 + (v1 - v0) * t, 2, 1.0e-9);
      if (!props.IsCurvatureDefined()) {
        continue;
      }
      const double bend = std::max(std::abs(props.MaxCurvature()), std::abs(props.MinCurvature()));
      if (bend > Precision::Confusion()) {
        radii.push_back(1.0 / bend);
      }
    }
  }
  if (radii.empty()) {
    return std::nullopt;
  }
  const auto middle = radii.begin() + static_cast<std::ptrdiff_t>(radii.size() / 2);
  std::nth_element(radii.begin(), middle, radii.end());
  return *middle;
}

// The part without the given faces (OCCT's defeaturing, the faces around
// continued until they close over them), names carried; null where they
// cannot close over them.
ShapePtr without_faces(const Shape& part, const std::vector<int>& faces) {
  const ShapePtr copy = working_copy(part);
  BRepAlgoAPI_Defeaturing remover;
  remover.SetShape(copy->occt());
  for (int f : faces) {
    remover.AddFaceToRemove(copy->face(f));
  }
  remover.SetRunParallel(false);
  remover.SetToFillHistory(true);
  try {
    build(remover);
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    return nullptr;
  }
  if (!remover.IsDone() || remover.HasErrors() ||
      remover.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature)) ||
      std::any_of(faces.begin(), faces.end(), [&](int f) { return !remover.IsDeleted(copy->face(f)); }) ||
      !is_valid(remover.Shape())) {
    return nullptr;
  }
  FaceNamer namer(remover.Shape());
  namer.carry(remover, *copy);
  return namer.shape();
}

// A rounding of a boss's foot: its names, the names of the boss's faces it
// met (its walls) and its radius.
struct FootRounding {
  NameList names;
  NameList walls;
  double radius = 0.0;
};

// A floating boss set apart from its roundings. A rounding is a face of
// the boss other than a plane that meets two other faces tangentially, its
// normal turning from one to the other (kRoundingTurn). One that meets the
// foot (the part's faces without names, on the body's surface) tangentially
// rounds the foot; a face that meets the foot or such a rounding is a wall
// (a rounded upright edge, a round boss's cylinder); the other roundings
// round the boss's top or edges away from the foot.
struct Unrounded {
  ShapePtr kept;  // without the foot's roundings: what is continued
  ShapePtr sharp; // without any rounding: whose faces bound the column
  bool upper = false;
  std::vector<FootRounding> feet;
};

// The part set apart from its roundings; none where it has no rounding
// or a rounding cannot be taken off.
std::optional<Unrounded> unrounded(const ShapePtr& part) {
  const int count = part->face_count();
  struct Touch {
    int other;
    int edge;
    bool tangent;
  };
  std::vector<std::vector<Touch>> touches(static_cast<std::size_t>(std::max(0, count)));
  for (int e = 0; e < part->edge_count(); ++e) {
    const std::array<int, 2> at = part->edge_faces(e);
    if (at[0] < 0 || at[1] < 0 || at[0] == at[1] || BRep_Tool::Degenerated(part->edge(e))) {
      continue;
    }
    const bool tangent = tangent_along(part->edge(e), part->face(at[0]), part->face(at[1]));
    touches[static_cast<std::size_t>(at[0])].push_back({at[1], e, tangent});
    touches[static_cast<std::size_t>(at[1])].push_back({at[0], e, tangent});
  }
  const auto foot_face = [&](int f) { return part->face_names(f).empty(); };
  std::vector<char> rounding(static_cast<std::size_t>(std::max(0, count)), 0);
  bool any = false;
  for (int i = 0; i < count; ++i) {
    if (foot_face(i) || face_plane(part->face(i))) {
      continue;
    }
    const std::vector<Touch>& around = touches[static_cast<std::size_t>(i)];
    for (std::size_t a = 0; a < around.size() && !rounding[static_cast<std::size_t>(i)]; ++a) {
      for (std::size_t b = a + 1; b < around.size(); ++b) {
        if (!around[a].tangent || !around[b].tangent || around[a].other == around[b].other) {
          continue;
        }
        const std::optional<double> turn =
            turn_across(part->face(i), part->edge(around[a].edge), part->edge(around[b].edge));
        if (turn && *turn > kRoundingTurn) {
          rounding[static_cast<std::size_t>(i)] = 1;
          any = true;
          break;
        }
      }
    }
  }
  if (!any) {
    return std::nullopt;
  }
  std::vector<char> foot(rounding.size(), 0);
  for (int i = 0; i < count; ++i) {
    const std::vector<Touch>& around = touches[static_cast<std::size_t>(i)];
    foot[static_cast<std::size_t>(i)] =
        rounding[static_cast<std::size_t>(i)] &&
        std::any_of(around.begin(), around.end(), [&](const Touch& t) { return t.tangent && foot_face(t.other); });
  }
  const auto wall = [&](int f) {
    const std::vector<Touch>& around = touches[static_cast<std::size_t>(f)];
    return !foot_face(f) && !foot[static_cast<std::size_t>(f)] &&
           std::any_of(around.begin(), around.end(),
                       [&](const Touch& t) { return foot_face(t.other) || foot[static_cast<std::size_t>(t.other)]; });
  };

  Unrounded result;
  std::vector<int> feet;
  std::vector<int> all;
  for (int i = 0; i < count; ++i) {
    if (!rounding[static_cast<std::size_t>(i)]) {
      continue;
    }
    if (foot[static_cast<std::size_t>(i)]) {
      FootRounding made;
      made.names = part->face_names(i);
      for (const Touch& t : touches[static_cast<std::size_t>(i)]) {
        if (!t.tangent || !wall(t.other)) {
          continue;
        }
        for (const std::string& name : part->face_names(t.other)) {
          if (std::find(made.walls.begin(), made.walls.end(), name) == made.walls.end()) {
            made.walls.push_back(name);
          }
        }
      }
      const std::optional<double> radius = rounding_radius(part->face(i));
      if (made.walls.empty() || !radius || !(*radius > Precision::Confusion())) {
        detail::shell_trace("feature: a rounding of the foot meets no wall or has no radius " +
                            box_text(part->face(i)));
        return std::nullopt;
      }
      made.radius = *radius;
      result.feet.push_back(made);
      feet.push_back(i);
      all.push_back(i);
    } else if (!wall(i)) {
      result.upper = true;
      all.push_back(i);
    }
  }
  if (all.empty()) {
    return std::nullopt;
  }
  result.kept = feet.empty() ? part : without_faces(*part, feet);
  result.sharp = result.upper ? without_faces(*part, all) : result.kept;
  if (!result.kept || !result.sharp) {
    detail::shell_trace("feature: the roundings could not be taken off the moved part");
    return std::nullopt;
  }
  detail::shell_trace("feature: " + std::to_string(feet.size()) + " rounding(s) of the foot and " +
                      std::to_string(all.size() - feet.size()) + " other(s) set aside");
  return result;
}

// The boss set apart from its roundings continued down to the body: the
// column of its faces without any rounding (continued_to_body), less what
// the roundings away from the foot take off the boss. Null as
// continued_to_body.
ShapePtr continued_unrounded(const Shape& material, const Unrounded& plain, double none, bool& open) {
  const ShapePtr reaching = continued_to_body(material, *plain.sharp, true, none, open);
  if (!reaching || !plain.upper) {
    return reaching;
  }
  const char* failure = "the moved faces could not be joined to the rest of the body at their new place";
  const ShapePtr taken = apply(BRepAlgoAPI_Cut(), *plain.sharp, {plain.kept}, failure);
  if (!(std::abs(volume_of(taken->occt())) > none)) {
    return reaching;
  }
  return apply(BRepAlgoAPI_Cut(), *reaching, {taken}, failure);
}

// The body with the boss's foot rounded again where its continued walls
// meet the body's faces (the edges between a face carrying a wall's name
// and a face of the body, which carries no name of `part`), each with its
// rounding's radius; the new faces carry the rounding's names.
ShapePtr rounded_again(const Shape& joined, const Shape& part, const std::vector<FootRounding>& feet) {
  const char* failure = "the moved faces' rounded foot could not be made again where they meet the rest of the body";
  NameList own;
  for (int i = 0; i < part.face_count(); ++i) {
    for (const std::string& name : part.face_names(i)) {
      own.push_back(name);
    }
  }
  const auto of_part = [&](const NameList& names) {
    return std::any_of(own.begin(), own.end(), [&](const std::string& name) { return face_matches(names, name); });
  };
  const ShapePtr copy = working_copy(joined);
  BRepFilletAPI_MakeFillet fillet(copy->occt());
  std::vector<std::pair<TopoDS_Edge, const FootRounding*>> added;
  for (int e = 0; e < copy->edge_count(); ++e) {
    const std::array<int, 2> at = copy->edge_faces(e);
    if (at[0] < 0 || at[1] < 0 || at[0] == at[1] || BRep_Tool::Degenerated(copy->edge(e))) {
      continue;
    }
    const FootRounding* found = nullptr;
    for (int side = 0; side < 2 && !found; ++side) {
      const NameList& wall = copy->face_names(at[side]);
      const NameList& other = copy->face_names(at[1 - side]);
      if (other.empty() || of_part(other)) {
        continue;
      }
      for (const FootRounding& each : feet) {
        if (std::any_of(each.walls.begin(), each.walls.end(),
                        [&](const std::string& name) { return face_matches(wall, name); })) {
          found = &each;
          break;
        }
      }
    }
    if (!found) {
      continue;
    }
    const TopoDS_Edge& edge = copy->edge(e);
    // An edge of a tangent chain another edge's rounding took is rounded
    // with it.
    if (fillet.Contour(edge) == 0) {
      fillet.Add(found->radius, edge);
    }
    added.emplace_back(edge, found);
  }
  if (added.empty()) {
    detail::shell_trace("feature: no edge where the continued walls meet the body to round again");
    throw std::runtime_error(failure);
  }
  try {
    build(fillet);
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    throw std::runtime_error(failure);
  }
  if (!fillet.IsDone() || fillet.Shape().IsNull() || !is_valid(fillet.Shape())) {
    throw std::runtime_error(failure);
  }
  // Each new face once, with the names of the roundings made along it.
  std::vector<std::pair<TopoDS_Shape, NameList>> made_faces;
  for (const auto& [edge, rounding] : added) {
    for (const TopoDS_Shape& made : fillet.Generated(edge)) {
      if (made.ShapeType() != TopAbs_FACE) {
        continue;
      }
      auto entry = std::find_if(made_faces.begin(), made_faces.end(),
                                [&](const std::pair<TopoDS_Shape, NameList>& m) { return m.first.IsSame(made); });
      if (entry == made_faces.end()) {
        made_faces.push_back({made, {}});
        entry = made_faces.end() - 1;
      }
      for (const std::string& name : rounding->names) {
        if (std::find(entry->second.begin(), entry->second.end(), name) == entry->second.end()) {
          entry->second.push_back(name);
        }
      }
    }
  }
  if (made_faces.empty()) {
    throw std::runtime_error(failure);
  }
  FaceNamer namer(fillet.Shape());
  namer.carry(fillet, *copy);
  for (const auto& [face, names] : made_faces) {
    namer.add(face, names, -1);
  }
  namer.finish();
  detail::shell_trace("feature: the foot rounded again along " + std::to_string(added.size()) + " edge(s)");
  return namer.shape();
}

} // namespace

FeatureRegion feature_region(const Shape& body, const std::vector<int>& faces) {
  if (faces.empty()) {
    throw std::invalid_argument("there are no faces to move");
  }

  // The body without the faces: the faces around extended over where they
  // were (a boss's plate with its top whole, a pocket filled). Where they
  // cannot close over them, the faces bound no feature that moves whole.
  // (On a copy: the body's own faces and edges stay as they are.)
  const ShapePtr copy = working_copy(body);
  BRepAlgoAPI_Defeaturing remover;
  remover.SetShape(copy->occt());
  for (int f : faces) {
    remover.AddFaceToRemove(copy->face(f));
  }
  remover.SetRunParallel(false);
  remover.SetToFillHistory(true);
  try {
    build(remover);
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    throw NotAFeature("the faces around the moved faces cannot close over them");
  }
  if (!remover.IsDone() || remover.HasErrors() ||
      remover.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature)) ||
      std::any_of(faces.begin(), faces.end(), [&](int f) { return !remover.IsDeleted(copy->face(f)); })) {
    throw NotAFeature("the faces around the moved faces cannot close over them");
  }
  // Only the moved faces go (mitcad#3469): where the faces around close
  // over them only by taking another face away too (a flat that cuts into
  // a hole whose round wall and chamfer move), that face would move with
  // the feature, though it stays where it is.
  for (int i = 0; i < copy->face_count(); ++i) {
    if (std::find(faces.begin(), faces.end(), i) == faces.end() && remover.IsDeleted(copy->face(i))) {
      throw NotAFeature("a face around the moved faces would go with them");
    }
  }
  ShapePtr base;
  {
    FaceNamer namer(remover.Shape());
    namer.carry(remover, *copy);
    base = namer.shape();
  }
  const double whole = std::max(std::abs(volume_of(copy->occt())), std::abs(volume_of(base->occt())));
  const double none = kNoVolume * std::max(whole, 1.0);

  // The feature: the region of the body outside the extended faces (a boss)
  // and the region inside them the body leaves empty (a pocket). Only the
  // moved faces' names go with it: its faces on the extended faces are
  // no faces of the body.
  const ShapePtr unnamed_base = std::make_shared<Shape>(base->occt());
  const char* failure = "the region the moved faces bound could not be found";
  const ShapePtr added = apply(BRepAlgoAPI_Cut(), *copy, {unnamed_base}, failure);
  const ShapePtr removed = apply(BRepAlgoAPI_Cut(), *unnamed_base, {copy}, failure);
  const bool adds = std::abs(volume_of(added->occt())) > none;
  const bool removes = std::abs(volume_of(removed->occt())) > none;
  if (!adds && !removes) {
    throw NotAFeature("the moved faces bound no region of the body");
  }
  FeatureRegion region;
  region.base = base;
  region.added = adds ? added : nullptr;
  region.removed = removes ? removed : nullptr;
  region.none = none;
  return region;
}

ShapePtr feature_joined(const Shape& body, const FeatureRegion& region, const ShapePtr& added,
                        const ShapePtr& removed, const std::vector<int>& faces, int first_face,
                        const std::string& feature) {
  const std::string first = primary_name(body, first_face);

  // The feature moved and joined to the body again (or cut from it): the
  // faces around are trimmed where they meet it.
  const char* joined = "the moved faces could not be joined to the rest of the body at their new place";
  const char* lost = "the moved faces would no longer meet the rest of the body: nothing would hold them "
                     "at their new place";
  // Where the moved feature no longer touches the body (a boss carried off
  // the concave face it stood on, over a flat that lies lower) or a moved
  // pocket would close inside it (its opening below a surface that lies
  // higher), the feature is continued along its own faces up to the body
  // as an extrusion up to the next face ends there (mitcad#5887,
  // continued_to_body); where it still meets the body, as it is. A boss
  // whose continued walls meet the body over part of its foot only (moved
  // partly over the body's edge) is ended where they meet it, its part past
  // the edge ending on their faces' continuation (mitcad#5934). A boss with
  // roundings is continued from its faces without them, its foot rounded
  // again where its walls meet the body with the radius read from the
  // rounding's face (mitcad#5941). A boss whose roundings cannot be taken
  // off and whose faces continued bound no column, and a pocket that would
  // still close inside the body are refused with their reasons.
  const char* rounded = "the moved faces would no longer meet the rest of the body, and their rounded faces "
                        "cannot be continued down to it";
  const char* sealed = "the moved pocket would close inside the body, leaving a sealed hollow there";
  ShapePtr result = region.base;
  if (added) {
    const int solids = std::max(1, solid_count(body.occt()));
    ShapePtr joined_body = apply(BRepAlgoAPI_Fuse(), *result, {added}, joined);
    if (solid_count(joined_body->occt()) > solids) {
      bool open = false;
      // A boss with roundings is continued without them, its foot
      // rounded again where it meets the body (mitcad#5941).
      const std::optional<Unrounded> plain = unrounded(added);
      const ShapePtr reaching = plain ? continued_unrounded(*result, *plain, region.none, open)
                                      : continued_to_body(*result, *added, true, region.none, open);
      if (!reaching) {
        throw std::runtime_error(open && has_rounded_faces(*added) ? rounded : lost);
      }
      joined_body = apply(BRepAlgoAPI_Fuse(), *result, {reaching}, joined);
      if (solid_count(joined_body->occt()) > solids) {
        throw std::runtime_error(lost);
      }
      if (plain && !plain->feet.empty()) {
        joined_body = rounded_again(*joined_body, *added, plain->feet);
      }
    }
    result = joined_body;
  }
  if (removed) {
    // What a cut takes is measured by itself: on free-form faces the quick
    // volumes of the body before and after differ by more than a small
    // pocket has (mitcad#7198).
    const auto takes_from = [&](const ShapePtr& tool) {
      const std::optional<double> shared = shared_volume(*result, tool->occt());
      return shared && *shared > region.none;
    };
    const int hollows = hollow_count(result->occt());
    ShapePtr cut = apply(BRepAlgoAPI_Cut(), *result, {removed}, joined);
    bool takes = takes_from(removed);
    if (!takes || hollow_count(cut->occt()) > hollows) {
      bool open = false;
      if (const ShapePtr reaching = continued_to_body(*result, *removed, false, region.none, open)) {
        const ShapePtr opened = apply(BRepAlgoAPI_Cut(), *result, {reaching}, joined);
        if (takes_from(reaching) && hollow_count(opened->occt()) <= hollows) {
          cut = opened;
          takes = true;
        }
      }
    }
    if (!takes) {
      throw std::runtime_error(lost);
    }
    // Never a closed void (mitcad#5934): where the pocket's faces,
    // continued, cannot open it to the surface, the move is refused.
    if (hollow_count(cut->occt()) > hollows) {
      throw std::runtime_error(sealed);
    }
    result = cut;
  }
  if (solid_count(result->occt()) == 0) {
    throw std::runtime_error("moving the faces leaves no body");
  }

  // The names: a face of the moved region that is no face of the body is a
  // step after the first moved face.
  FaceNamer namer(result->occt());
  for (int i = 0; i < result->face_count(); ++i) {
    const NameList& names = result->face_names(i);
    if (names.empty()) {
      namer.add(result->face(i), face_name(feature, "step", first));
    } else {
      namer.add(result->face(i), names, -1);
    }
  }
  namer.finish();
  result = namer.shape();
  // Every moved face is still there: none ends up inside the body.
  for (int f : faces) {
    for (const std::string& name : body.face_names(f)) {
      bool found = false;
      for (int i = 0; i < result->face_count() && !found; ++i) {
        found = face_matches(result->face_names(i), name);
      }
      if (!found) {
        throw std::runtime_error("a moved face would end up inside the body");
      }
    }
  }
  require_valid(result->occt(), "moving the faces");
  return result;
}

ShapePtr move_feature_faces(const Shape& body, const std::vector<int>& faces, const gp_Trsf& motion,
                            const std::string& feature) {
  const FeatureRegion region = feature_region(body, faces);
  return feature_joined(body, region, region.added ? moved_by(*region.added, motion) : nullptr,
                        region.removed ? moved_by(*region.removed, motion) : nullptr, faces, faces.front(),
                        feature);
}

// Faces moved or offset through the regions they enclose with the faces
// around them (mitcad#3469; replace.hpp).

namespace {

// The first point of a grid over the face's parameters (3, then 8, then 24
// cells a side) that lies inside the face, where the surface has a normal
// and `out(point, normal)` tells the direction out of the material there
// (the unit normal or its reverse; none where it cannot tell), with that
// direction. None where no such point is found.
template <class Out>
std::optional<std::pair<gp_Pnt, gp_Vec>> first_outward(const TopoDS_Face& face, const Out& out) {
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
  const BRepAdaptor_Surface surface(face);
  for (const int cells : {3, 8, 24}) {
    for (int a = 0; a < cells; ++a) {
      for (int b = 0; b < cells; ++b) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / cells, v0 + (v1 - v0) * (b + 0.5) / cells);
        if (inside.Perform(uv) != TopAbs_IN) {
          continue;
        }
        gp_Pnt p;
        gp_Vec du;
        gp_Vec dv;
        surface.D1(uv.X(), uv.Y(), p, du, dv);
        gp_Vec normal = du.Crossed(dv);
        if (normal.Magnitude() < 1.0e-12) {
          continue;
        }
        normal.Normalize();
        if (const std::optional<gp_Vec> direction = out(p, normal)) {
          return std::make_pair(p, *direction);
        }
      }
    }
  }
  return std::nullopt;
}

// Out of the material by the solid's classification of the points just off
// the face (`state`: a point's state in the body): the side whose point is
// outside the body while the other side's is inside.
template <class State>
std::optional<gp_Vec> classified_outward(const gp_Pnt& p, const gp_Vec& normal, const State& state) {
  for (const double step : {1.0e-3, 1.0e-4}) {
    const TopAbs_State ahead = state(p.Translated(normal * step));
    const TopAbs_State behind = state(p.Translated(normal * -step));
    if (ahead == TopAbs_OUT && behind == TopAbs_IN) {
      return normal;
    }
    if (ahead == TopAbs_IN && behind == TopAbs_OUT) {
      return normal.Reversed();
    }
  }
  return std::nullopt;
}

// A point inside the face with the face's normal there pointing out of the
// body's material (none where the face holds no such point).
std::optional<std::pair<gp_Pnt, gp_Vec>> outward_at(const Shape& body, const TopoDS_Face& face) {
  BRepClass3d_SolidClassifier classifier(body.occt());
  return first_outward(face, [&](const gp_Pnt& p, const gp_Vec& normal) {
    return classified_outward(p, normal, [&](const gp_Pnt& q) {
      classifier.Perform(q, Precision::Confusion());
      return classifier.State();
    });
  });
}

// outward_at for the faces of one body, each told by what it bounds
// (mitcad#5946). A face that bounds a solid of the body on one side, as the
// faces of a solid's closed shells do, has the material behind its outer
// normal: its surface's normal, reversed where the solid holds the face
// reversed (OCCT's orientation of a solid's faces). Other faces (of a body
// without solids, or inside a solid, held both ways or neither) are told
// by classifying the points just off them, as outward_at does, by one
// classifier of the body loaded once. outward_at classified two points a
// face, each by a classifier of the whole body made for it, which samples
// every face of the body; beside a thread whose faces run over all its
// turns, the three faces of a cylinder's offset took 1.45 to 2.12 s of the
// regions' 1.96 to 2.73 s that way, while the faces themselves said it.
class MaterialSides {
public:
  explicit MaterialSides(const Shape& body) : m_body(body) {
    for (TopExp_Explorer solid(body.occt(), TopAbs_SOLID); solid.More(); solid.Next()) {
      for (TopExp_Explorer it(solid.Current(), TopAbs_FACE); it.More(); it.Next()) {
        const TopAbs_Orientation orientation = it.Current().Orientation();
        const int side = orientation == TopAbs_FORWARD ? 1 : orientation == TopAbs_REVERSED ? -1 : 0;
        if (int* seen = m_sides.ChangeSeek(it.Current())) {
          *seen = *seen == side ? side : 0;
        } else {
          m_sides.Bind(it.Current(), side);
        }
      }
    }
  }
  MaterialSides(const MaterialSides&) = delete;
  MaterialSides& operator=(const MaterialSides&) = delete;
  MaterialSides(MaterialSides&&) = delete;
  MaterialSides& operator=(MaterialSides&&) = delete;
  ~MaterialSides() = default;

  // A point inside the face with the face's normal there pointing out of
  // the body's material (none where the face holds no such point).
  std::optional<std::pair<gp_Pnt, gp_Vec>> at(const TopoDS_Face& face) {
    const int* side = m_sides.Seek(face);
    if (side != nullptr && *side != 0) {
      const double sign = *side;
      return first_outward(face, [&](const gp_Pnt&, const gp_Vec& normal) {
        return std::optional<gp_Vec>(normal * sign);
      });
    }
    if (!m_classifier) {
      m_classifier = std::make_unique<BRepClass3d_SolidClassifier>();
      m_classifier->Load(m_body.occt());
    }
    BRepClass3d_SolidClassifier& classifier = *m_classifier;
    return first_outward(face, [&](const gp_Pnt& p, const gp_Vec& normal) {
      return classified_outward(p, normal, [&](const gp_Pnt& q) {
        classifier.Perform(q, Precision::Confusion());
        return classifier.State();
      });
    });
  }

private:
  const Shape& m_body;
  // Each face of the body's solids: 1 held forward, -1 reversed, 0 both
  // ways or neither.
  NCollection_DataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher> m_sides;
  std::unique_ptr<BRepClass3d_SolidClassifier> m_classifier;
};

// Which side of a face's surface a point lies on: a value positive out of
// the material (where the face's outer normal points), negative in it and
// zero on the surface. For planes, cylinders, cones (the nappe the face is
// on), spheres and tori the signed distance from the whole surface; for
// other surfaces from the point's projection onto it. A moved face's side
// is the side of the point moved back; an offset face's, the distance less
// the offset.
class Side {
public:
  Side(MaterialSides& material, const TopoDS_Face& face)
      : m_geometry(BRep_Tool::Surface(face)) {
    const BRepAdaptor_Surface adaptor(face, false);
    m_type = adaptor.GetType();
    switch (m_type) {
    case GeomAbs_Plane:
      m_plane = adaptor.Plane();
      break;
    case GeomAbs_Cylinder:
      m_cylinder = adaptor.Cylinder();
      break;
    case GeomAbs_Cone:
      m_cone = adaptor.Cone();
      break;
    case GeomAbs_Sphere:
      m_sphere = adaptor.Sphere();
      break;
    case GeomAbs_Torus:
      m_torus = adaptor.Torus();
      break;
    default:
      break;
    }
    const auto at = material.at(face);
    if (!at) {
      throw std::runtime_error("a face around the moved faces has no side out of the material");
    }
    const double step = 1.0e-3;
    const double change = raw(at->first.Translated(at->second * step)) - raw(at->first.Translated(at->second * -step));
    if (!(std::abs(change) > 1.0e-9)) {
      throw std::runtime_error("a face around the moved faces has no side out of the material");
    }
    m_sign = change > 0.0 ? 1.0 : -1.0;
    m_outward = at->second;
    m_on = at->first;
  }

  double value(const gp_Pnt& p) const {
    const gp_Pnt q = m_back ? p.Transformed(*m_back) : p;
    return m_sign * raw(q) - m_offset;
  }
  bool outside(const gp_Pnt& p) const { return value(p) > 0.0; }

  Side moved(const gp_Trsf& motion) const {
    Side side = *this;
    side.m_back = motion.Inverted();
    return side;
  }
  Side offset(double distance) const {
    Side side = *this;
    side.m_offset = distance;
    return side;
  }

  // The face's outer normal at a point inside it, and that point.
  const gp_Vec& outward() const { return m_outward; }
  const gp_Pnt& on() const { return m_on; }

private:
  double raw(const gp_Pnt& p) const {
    switch (m_type) {
    case GeomAbs_Plane: {
      const gp_Pln plane = m_plane;
      return gp_Vec(plane.Location(), p).Dot(gp_Vec(plane.Axis().Direction()));
    }
    case GeomAbs_Cylinder: {
      const gp_Cylinder cylinder = m_cylinder;
      return gp_Lin(cylinder.Axis()).Distance(p) - cylinder.Radius();
    }
    case GeomAbs_Cone: {
      // (Past the apex the radius is negative: the other nappe is no
      // surface of the face's, and lies outside.)
      const gp_Cone cone = m_cone;
      const gp_Ax1 axis = cone.Axis();
      const double along = gp_Vec(axis.Location(), p).Dot(gp_Vec(axis.Direction()));
      const double radius = cone.RefRadius() + along * std::tan(cone.SemiAngle());
      return (gp_Lin(axis).Distance(p) - radius) * std::cos(cone.SemiAngle());
    }
    case GeomAbs_Sphere: {
      const gp_Sphere sphere = m_sphere;
      return p.Distance(sphere.Location()) - sphere.Radius();
    }
    case GeomAbs_Torus: {
      const gp_Torus torus = m_torus;
      const gp_Ax1 axis = torus.Axis();
      const double along = gp_Vec(axis.Location(), p).Dot(gp_Vec(axis.Direction()));
      return std::hypot(gp_Lin(axis).Distance(p) - torus.MajorRadius(), along) - torus.MinorRadius();
    }
    default: {
      GeomAPI_ProjectPointOnSurf projection(p, m_geometry);
      if (projection.NbPoints() == 0) {
        throw std::runtime_error("a point could not be placed against a face around the moved faces");
      }
      double u = 0;
      double v = 0;
      projection.LowerDistanceParameters(u, v);
      gp_Pnt q;
      gp_Vec du;
      gp_Vec dv;
      m_geometry->D1(u, v, q, du, dv);
      gp_Vec normal = du.Crossed(dv);
      if (normal.Magnitude() < 1.0e-12) {
        return 0.0;
      }
      normal.Normalize();
      return gp_Vec(q, p).Dot(normal);
    }
    }
  }

  GeomAbs_SurfaceType m_type = GeomAbs_OtherSurface;
  gp_Pln m_plane;
  gp_Cylinder m_cylinder;
  gp_Cone m_cone;
  gp_Sphere m_sphere;
  gp_Torus m_torus;
  occ::handle<Geom_Surface> m_geometry;
  double m_sign = 1.0;
  std::optional<gp_Trsf> m_back;
  double m_offset = 0.0;
  gp_Vec m_outward;
  gp_Pnt m_on;
};

// Points inside the face (up to `count`).
std::vector<gp_Pnt> points_inside(const TopoDS_Face& face, std::size_t count) {
  std::vector<gp_Pnt> points;
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
  const BRepAdaptor_Surface surface(face);
  for (const int cells : {3, 8}) {
    for (int a = 0; a < cells && points.size() < count; ++a) {
      for (int b = 0; b < cells && points.size() < count; ++b) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / cells, v0 + (v1 - v0) * (b + 0.5) / cells);
        if (inside.Perform(uv) == TopAbs_IN) {
          points.push_back(surface.Value(uv.X(), uv.Y()));
        }
      }
    }
    if (!points.empty()) {
      break;
    }
  }
  return points;
}

// True when points inside the face lie on the other face's surface. (lies_on
// samples along a diagonal of the face's parameter range, which for a
// right triangle is its long side: a small triangle beside a slanted wall,
// its long side on the wall, counted as on the wall's plane.)
bool whole_on(const TopoDS_Face& face, const TopoDS_Face& other) {
  const std::vector<gp_Pnt> points = points_inside(face, 5);
  if (points.empty()) {
    return lies_on(face, other);
  }
  const occ::handle<Geom_Surface> target = BRep_Tool::Surface(other);
  return std::all_of(points.begin(), points.end(), [&](const gp_Pnt& p) {
    GeomAPI_ProjectPointOnSurf projection(p, target);
    return projection.NbPoints() > 0 && projection.LowerDistance() <= 1.0e-6;
  });
}

// A face on the offset of the face's surface by `distance` along `outward`
// (its outer normal at `on`), continued as `extended` continues faces; none
// where the offset leaves no surface (a cylinder, sphere or tube offset
// towards its axis or centre by its radius or more). The offsets of
// planes, cylinders, cones, spheres and tori are made as such (a cone's
// past its apex is the cone of the same axis and angle whose nappe lies
// that far from the face's).
std::optional<TopoDS_Face> offset_extended(const TopoDS_Face& face, const gp_Pnt& on, const gp_Vec& outward,
                                           double distance, const Bnd_Box& around) {
  if (const auto plane = face_plane(face)) {
    gp_Pln moved = *plane;
    moved.Translate(outward.Normalized() * distance);
    return plane_face(moved, around);
  }
  const BRepAdaptor_Surface adaptor(face, false);
  // The distance away from an axis (or centre) where the outer normal
  // points away from it, else towards it.
  const auto away_from = [&](const gp_Ax1& axis) {
    const gp_Vec from(axis.Location(), on);
    const gp_Vec radial = from - gp_Vec(axis.Direction()) * from.Dot(gp_Vec(axis.Direction()));
    return outward.Dot(radial) < 0.0 ? -distance : distance;
  };
  constexpr double kNoRadius = 1.0e-9;
  switch (adaptor.GetType()) {
  case GeomAbs_Cylinder: {
    gp_Cylinder cylinder = adaptor.Cylinder();
    const double radius = cylinder.Radius() + away_from(cylinder.Axis());
    if (!(radius > kNoRadius)) {
      return std::nullopt;
    }
    cylinder.SetRadius(radius);
    const double along = gp_Vec(cylinder.Location(), on).Dot(gp_Vec(cylinder.Axis().Direction()));
    return extended(BRepBuilderAPI_MakeFace(cylinder, 0.0, kTwoPi, along - 1.0, along + 1.0).Face(), around);
  }
  case GeomAbs_Cone: {
    const gp_Cone cone = adaptor.Cone();
    const gp_Ax1 axis = cone.Axis();
    const double angle = cone.SemiAngle();
    // The radius at a height along the axis grows by the distance over the
    // angle's cosine; the new cone is placed where its radius is positive.
    const double grow = away_from(axis) / std::cos(angle);
    const double at = gp_Vec(axis.Location(), on).Dot(gp_Vec(axis.Direction()));
    const auto radius_at = [&](double z) { return cone.RefRadius() + z * std::tan(angle) + grow; };
    double z = at;
    if (!(radius_at(z) > kNoRadius)) {
      z = at + (1.0 + std::abs(radius_at(at)) - radius_at(at)) / std::tan(angle);
    }
    gp_Ax3 position = cone.Position();
    position.Translate(gp_Vec(axis.Direction()) * z);
    const gp_Cone moved(position, angle, radius_at(z));
    return extended(BRepBuilderAPI_MakeFace(moved, 0.0, kTwoPi, -1.0e-3, 1.0e-3).Face(), around);
  }
  case GeomAbs_Sphere: {
    gp_Sphere sphere = adaptor.Sphere();
    const gp_Vec from(sphere.Location(), on);
    const double radius = sphere.Radius() + (outward.Dot(from) < 0.0 ? -distance : distance);
    if (!(radius > kNoRadius)) {
      return std::nullopt;
    }
    sphere.SetRadius(radius);
    return BRepBuilderAPI_MakeFace(sphere).Face();
  }
  case GeomAbs_Torus: {
    gp_Torus torus = adaptor.Torus();
    // Away from the tube's middle circle.
    const gp_Ax1 axis = torus.Axis();
    const gp_Vec from(axis.Location(), on);
    gp_Vec radial = from - gp_Vec(axis.Direction()) * from.Dot(gp_Vec(axis.Direction()));
    if (radial.Magnitude() < kNoRadius) {
      throw std::runtime_error("the offset of a moved face could not be made");
    }
    radial.Normalize();
    const gp_Pnt middle = axis.Location().Translated(radial * torus.MajorRadius());
    const double radius = torus.MinorRadius() + (outward.Dot(gp_Vec(middle, on)) < 0.0 ? -distance : distance);
    if (!(radius > kNoRadius)) {
      return std::nullopt;
    }
    torus.SetMinorRadius(radius);
    return BRepBuilderAPI_MakeFace(torus).Face();
  }
  default:
    break;
  }
  // Other surfaces: on their offset surface, whose parameters are its
  // basis's.
  try {
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    GeomAPI_ProjectPointOnSurf projection(on, surface);
    if (projection.NbPoints() == 0) {
      throw std::runtime_error("the offset of a moved face could not be made");
    }
    double u = 0;
    double v = 0;
    projection.LowerDistanceParameters(u, v);
    gp_Pnt p;
    gp_Vec du;
    gp_Vec dv;
    surface->D1(u, v, p, du, dv);
    const double sign = du.Crossed(dv).Dot(outward) < 0.0 ? -1.0 : 1.0;
    const occ::handle<Geom_OffsetSurface> offset = new Geom_OffsetSurface(surface, sign * distance, true);
    double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const std::optional<TopoDS_Face> made = face_on(offset, u0, u1, v0, v1, TopLoc_Location());
    if (!made) {
      throw std::runtime_error("the offset of a moved face could not be made");
    }
    return extended(*made, around);
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    throw std::runtime_error("the offset of a moved face could not be made");
  }
}

// A point inside the solid: just off a point inside one of its faces.
std::optional<gp_Pnt> point_in(const TopoDS_Shape& solid) {
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
    const BRepAdaptor_Surface surface(face);
    for (const int cells : {1, 3, 8}) {
      for (int a = 0; a < cells; ++a) {
        for (int b = 0; b < cells; ++b) {
          const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / cells, v0 + (v1 - v0) * (b + 0.5) / cells);
          if (inside.Perform(uv) != TopAbs_IN) {
            continue;
          }
          gp_Pnt p;
          gp_Vec du;
          gp_Vec dv;
          surface.D1(uv.X(), uv.Y(), p, du, dv);
          gp_Vec normal = du.Crossed(dv);
          if (normal.Magnitude() < 1.0e-12) {
            continue;
          }
          normal.Normalize();
          for (const double step : {1.0e-2, 1.0e-3, 1.0e-4}) {
            for (const double side : {1.0, -1.0}) {
              const gp_Pnt off = p.Translated(normal * (side * step));
              BRepClass3d_SolidClassifier in_solid(solid, off, Precision::Confusion());
              if (in_solid.State() == TopAbs_IN) {
                return off;
              }
            }
          }
        }
      }
    }
  }
  return std::nullopt;
}

// The cells the faces divide space into (BOPAlgo_MakerVolume: the regions
// closed by the faces alone).
void divide(BOPAlgo_MakerVolume& maker, const std::vector<TopoDS_Face>& faces) {
  for (const TopoDS_Face& face : faces) {
    maker.AddArgument(face);
  }
  maker.SetRunParallel(false);
  maker.SetNonDestructive(true);
  maker.SetAvoidInternalShapes(true);
  maker.SetIntersect(true);
  detail::interruptible([&](const Message_ProgressRange& range) { maker.Perform(range); });
  if (maker.HasErrors()) {
    throw std::runtime_error("the moved faces and the faces around them do not divide the space around them");
  }
}

// Faces on one surface, continued along it, with the names of the body's
// faces on it.
struct Sheet {
  TopoDS_Face extended;
  NameList names;
  std::vector<int> faces;
};

void add_names(NameList& names, const NameList& more) {
  for (const std::string& name : more) {
    if (std::find(names.begin(), names.end(), name) == names.end()) {
      names.push_back(name);
    }
  }
}

// The steps of move_through_region timed (mitcad#5946): each step's seconds
// on the wall clock and what it counted, written in one line through
// `write` when the move ends (built, or failed in the step after the last
// one named). Nothing without `write`.
class RegionSteps {
public:
  explicit RegionSteps(void (*write)(const std::string&))
      : m_write(write), m_exceptions(std::uncaught_exceptions()), m_began(Clock::now()), m_last(m_began) {}
  RegionSteps(const RegionSteps&) = delete;
  RegionSteps& operator=(const RegionSteps&) = delete;
  RegionSteps(RegionSteps&&) = delete;
  RegionSteps& operator=(RegionSteps&&) = delete;
  ~RegionSteps() {
    if (m_write == nullptr) {
      return;
    }
    try {
      const bool failed = std::uncaught_exceptions() > m_exceptions;
      char text[80];
      std::snprintf(text, sizeof text, " in %.3f s; its steps: ", seconds_since(m_began));
      std::string line = std::string("the regions the faces enclose, step by step: ") +
                         (failed ? "failed" : "built") + text + (m_steps.empty() ? "none ended" : m_steps);
      if (failed) {
        std::snprintf(text, sizeof text, "; then %.3f s to the failure", seconds_since(m_last));
        line += text;
      }
      m_write(line);
    } catch (...) {
      // (A trace line that could not be written is left out.)
    }
  }
  // The step `what` ended now; `count` what it counted (left out when
  // negative), in `of` words.
  void ended(const char* what, int count = -1, const char* of = "") {
    if (m_write == nullptr) {
      return;
    }
    const Clock::time_point now = Clock::now();
    char text[80];
    std::snprintf(text, sizeof text, " %.3f s", std::chrono::duration<double>(now - m_last).count());
    m_steps += (m_steps.empty() ? "" : ", ") + std::string(what) + text;
    if (count >= 0) {
      m_steps += " (" + std::to_string(count) + " " + of + ")";
    }
    m_last = now;
  }

private:
  using Clock = std::chrono::steady_clock;
  static double seconds_since(Clock::time_point from) {
    return std::chrono::duration<double>(Clock::now() - from).count();
  }
  void (*m_write)(const std::string&);
  int m_exceptions;
  Clock::time_point m_began;
  Clock::time_point m_last;
  std::string m_steps;
};

} // namespace

ShapePtr move_through_region(const Shape& body, const std::vector<int>& faces, const FaceMotion& how,
                             const std::string& feature, void (*steps)(const std::string&)) {
  if (faces.empty()) {
    throw std::invalid_argument("there are no faces to move");
  }
  RegionSteps timed(steps);
  const std::set<int> sources(faces.begin(), faces.end());
  const std::string first = primary_name(body, faces.front());

  // The space the faces are continued through: the body where it is and,
  // moved, where it goes, enlarged.
  Bnd_Box around = box_of(body.occt());
  if (how.motion && !around.IsVoid()) {
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    around.Get(x0, y0, z0, x1, y1, z1);
    for (const double x : {x0, x1}) {
      for (const double y : {y0, y1}) {
        for (const double z : {z0, z1}) {
          around.Add(gp_Pnt(x, y, z).Transformed(*how.motion));
        }
      }
    }
  }
  around.Enlarge(0.25 * std::max(1.0, diagonal(around)) + std::abs(how.offset));

  // The moved faces by their surfaces, and the faces around them (the
  // walls) by theirs, each with the side of the body's material it bounds.
  MaterialSides material(body);
  std::vector<Sheet> moved;
  std::vector<Side> old_sides;
  for (int f : faces) {
    const TopoDS_Face& face = body.face(f);
    auto sheet = std::find_if(moved.begin(), moved.end(), [&](const Sheet& s) { return whole_on(face, s.extended); });
    if (sheet == moved.end()) {
      moved.push_back({extended(face, around), {}, {}});
      old_sides.emplace_back(material, face);
      sheet = moved.end() - 1;
    }
    add_names(sheet->names, body.face_names(f));
    sheet->faces.push_back(f);
  }
  std::vector<Sheet> walls;
  std::vector<Side> wall_sides;
  for (int n : neighbours_of(body, sources)) {
    const TopoDS_Face& face = body.face(n);
    if (std::any_of(moved.begin(), moved.end(), [&](const Sheet& s) { return whole_on(face, s.extended); })) {
      // A piece of a moved face's surface that stays (a seam).
      throw std::runtime_error("a face around the moved faces lies on the surface of a moved face");
    }
    auto wall = std::find_if(walls.begin(), walls.end(), [&](const Sheet& s) { return whole_on(face, s.extended); });
    if (wall == walls.end()) {
      walls.push_back({extended(face, around), {}, {}});
      wall_sides.emplace_back(material, face);
      wall = walls.end() - 1;
    }
    add_names(wall->names, body.face_names(n));
    wall->faces.push_back(n);
  }
  if (walls.empty()) {
    throw std::runtime_error("the moved faces have no faces around them");
  }
  // With the shell trace on (mitcad#5411): each moved surface and each wall
  // by its count of faces, its first name and the box of its first face, so
  // that a region taken or kept at the wrong place can be told by its
  // signature below (a letter per surface, the moved ones first).
  const auto sheet_text = [&](const Sheet& sheet) {
    return std::to_string(sheet.faces.size()) + " faces, " +
           (sheet.names.empty() ? std::string("unnamed") : sheet.names.front()) +
           (sheet.names.size() > 1 ? " and " + std::to_string(sheet.names.size() - 1) + " more names" : std::string()) +
           ", " + box_text(body.face(sheet.faces.front()));
  };
  if (shell_tracing()) {
    for (std::size_t s = 0; s < moved.size(); ++s) {
      shell_trace("region of moved faces: moved surface " + std::to_string(s) + ": " + sheet_text(moved[s]));
    }
    for (std::size_t w = 0; w < walls.size(); ++w) {
      shell_trace("region of moved faces: wall " + std::to_string(w) + ": " + sheet_text(walls[w]));
    }
  }

  // The moved surfaces at their new place, with their sides there.
  std::vector<std::optional<TopoDS_Face>> new_faces; // none: the offset leaves no surface
  std::vector<Side> new_sides;
  for (std::size_t s = 0; s < moved.size(); ++s) {
    const TopoDS_Face& face = body.face(moved[s].faces.front());
    if (how.motion) {
      BRepBuilderAPI_Transform transform(face, *how.motion, true);
      if (!transform.IsDone()) {
        throw std::runtime_error("the moved faces could not be moved");
      }
      new_faces.push_back(extended(TopoDS::Face(transform.Shape()), around));
      new_sides.push_back(old_sides[s].moved(*how.motion));
    } else {
      new_faces.push_back(offset_extended(face, old_sides[s].on(), old_sides[s].outward(), how.offset, around));
      new_sides.push_back(old_sides[s].offset(how.offset));
    }
  }
  timed.ended("the surfaces continued", static_cast<int>(moved.size() + walls.size()), "surfaces");

  // Which sides of the surfaces a point lies on: out of the material of
  // each moved surface, then of each wall.
  using Sides = std::vector<bool>;
  const auto sides_of = [&](const gp_Pnt& p, const std::vector<Side>& of_moved) {
    Sides result;
    for (const Side& side : of_moved) {
      result.push_back(side.outside(p));
    }
    for (const Side& side : wall_sides) {
      result.push_back(side.outside(p));
    }
    return result;
  };
  // A region's sides as text for the trace: 'o' out of the material of a
  // surface, 'i' in it, the moved surfaces before the '|', the walls after.
  const auto sides_text = [&](const Sides& sides) {
    std::string text;
    for (std::size_t i = 0; i < sides.size(); ++i) {
      if (i == moved.size()) {
        text += '|';
      }
      text += sides[i] ? 'o' : 'i';
    }
    return text;
  };

  // The regions the moved faces as they are and the walls close, with a
  // moved face among their sides: hollows of the body (wholly outside it)
  // and parts of it (wholly inside). A region partly inside reaches past
  // the body's other faces and is none of them.
  std::vector<TopoDS_Face> arguments;
  for (int f : faces) {
    arguments.push_back(body.face(f));
  }
  for (const Sheet& wall : walls) {
    arguments.push_back(wall.extended);
  }
  BOPAlgo_MakerVolume regions;
  divide(regions, arguments);
  timed.ended("the space divided by the faces as they are");
  ShapeMap face_images;
  for (int f : faces) {
    for (const TopoDS_Shape& image : images_in(regions, body.face(f))) {
      face_images.Add(image);
    }
  }
  const auto images_of = [&](BOPAlgo_MakerVolume& maker, const std::vector<Sheet>& sheets) {
    std::vector<ShapeMap> images(sheets.size());
    for (std::size_t w = 0; w < sheets.size(); ++w) {
      for (const TopoDS_Shape& image : images_in(maker, sheets[w].extended)) {
        images[w].Add(image);
      }
    }
    return images;
  };
  const std::vector<ShapeMap> region_walls = images_of(regions, walls);
  // The cells with the names of the walls they lie on (`walls_of`) and of
  // the moved surfaces (`moved_of`, their images `moved_images`).
  const auto named_cell = [&](const TopoDS_Shape& solid, const std::vector<ShapeMap>& walls_of,
                              const std::vector<ShapeMap>* moved_images) {
    std::vector<Shape::NamedFace> named;
    for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
      bool done = false;
      for (std::size_t w = 0; w < walls.size() && !done; ++w) {
        if (walls_of[w].Contains(f.Current())) {
          named.push_back({f.Current(), walls[w].names});
          done = true;
        }
      }
      for (std::size_t s = 0; moved_images != nullptr && s < moved.size() && !done; ++s) {
        if ((*moved_images)[s].Contains(f.Current())) {
          named.push_back({f.Current(), moved[s].names});
          done = true;
        }
      }
    }
    return std::make_shared<Shape>(solid, named);
  };
  std::vector<ShapePtr> hollows;
  std::vector<ShapePtr> parts;
  int measured = 0;
  for (TopExp_Explorer it(regions.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
    bool bounded_by_face = false;
    for (TopExp_Explorer f(it.Current(), TopAbs_FACE); f.More() && !bounded_by_face; f.Next()) {
      bounded_by_face = face_images.Contains(f.Current());
    }
    if (!bounded_by_face) {
      continue;
    }
    const auto [volume, precise] = piece_volume(it.Current());
    if (!(volume > 0.0)) {
      continue;
    }
    ++measured;
    const std::optional<double> inside =
        precise ? volume_inside(body, it.Current(), true) : std::optional<double>();
    const double share = inside ? *inside / volume : inside_share(body, it.Current(), volume);
    if (share <= kMixed) {
      hollows.push_back(named_cell(it.Current(), region_walls, nullptr));
    } else if (share >= 1.0 - kMixed) {
      parts.push_back(named_cell(it.Current(), region_walls, nullptr));
    }
    if (shell_tracing()) {
      char text[120];
      std::snprintf(text, sizeof text, "volume %.6f, %.4f of it inside the body, ", volume, share);
      shell_trace(std::string("region of moved faces: a region of the faces as they are, ") +
                  (share <= kMixed ? "a hollow" : share >= 1.0 - kMixed ? "a part" : "partly inside, left") + ", " +
                  text + box_text(it.Current()));
    }
  }
  timed.ended("the regions the moved faces bound measured inside the body", measured,
              "regions, a boolean operation with the body each");
  if (hollows.empty() && parts.empty()) {
    throw std::runtime_error("the moved faces and the faces around them enclose no region of the body or of "
                             "its hollows");
  }

  // The regions described by the sides of the surfaces: the cells of the
  // moved surfaces continued and the walls inside each region, each on its
  // own sides.
  std::set<Sides> hollow_sides;
  std::set<Sides> part_sides;
  // The sides of the cells in neither (the body's material away from the
  // moved faces, or space outside it). Sides alone do not tell every cell
  // apart: beside a convex rounding, the corner it took away (a hollow) lies
  // outside the rounding's cylinder and on the material side of both faces
  // it joins, as does the material far behind them, the cylinder between
  // the two (mitcad#5411: a far wall's foot rounding under its chamfer).
  std::set<Sides> other_sides;
  // Each of those cells with its sides and what it is (below: a cell at the
  // new place matched to the nearest of them).
  enum class Kind { other, hollow, part };
  struct OldCell {
    Sides sides;
    TopoDS_Shape solid;
    Kind kind;
  };
  std::vector<OldCell> old_cells;
  // The continued surfaces' cells must outlive `old_cells`' solids.
  BOPAlgo_MakerVolume cells;
  {
    std::vector<TopoDS_Face> continued;
    for (const Sheet& sheet : moved) {
      continued.push_back(sheet.extended);
    }
    for (const Sheet& wall : walls) {
      continued.push_back(wall.extended);
    }
    divide(cells, continued);
    using Classifiers = std::vector<std::unique_ptr<BRepClass3d_SolidClassifier>>;
    const auto classifiers_of = [](const std::vector<ShapePtr>& list) {
      Classifiers out;
      for (const ShapePtr& region : list) {
        out.push_back(std::make_unique<BRepClass3d_SolidClassifier>(region->occt()));
      }
      return out;
    };
    const Classifiers in_hollows = classifiers_of(hollows);
    const Classifiers in_parts = classifiers_of(parts);
    for (TopExp_Explorer it(cells.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
      const std::optional<gp_Pnt> p = point_in(it.Current());
      if (!p) {
        continue;
      }
      const auto within = [&](const Classifiers& list) {
        return std::any_of(list.begin(), list.end(), [&](const auto& classifier) {
          classifier->Perform(*p, Precision::Confusion());
          return classifier->State() == TopAbs_IN;
        });
      };
      const Sides sides = sides_of(*p, old_sides);
      Kind kind = Kind::other;
      if (within(in_hollows)) {
        hollow_sides.insert(sides);
        kind = Kind::hollow;
      } else if (within(in_parts)) {
        part_sides.insert(sides);
        kind = Kind::part;
      } else {
        other_sides.insert(sides);
      }
      old_cells.push_back({sides, it.Current(), kind});
    }
  }
  timed.ended("the cells of the continued surfaces told apart");
  // A hollow's or a part's sides that a cell in neither also has: a cell at
  // the new place with them is that hollow or part by where it lies
  // (`decide` below), not by its sides alone.
  std::set<Sides> shared_sides;
  for (const std::set<Sides>* of : {&hollow_sides, &part_sides}) {
    for (const Sides& sides : *of) {
      if (other_sides.count(sides) > 0) {
        shared_sides.insert(sides);
      }
    }
  }
  // Whether a cell at the new place with shared sides is the hollow or part
  // (`kind`, the old regions of that kind `regions_of_kind`), and how that
  // was told, for the trace. The cell is compared where the old cells are:
  // a moved one taken back by the motion, an offset one where it is.
  //
  // - It is the region where it overlaps it (by more than kMixed of its
  //   volume).
  // - It is not where it overlaps a cell of the same sides in neither (the
  //   material away from the moved faces, or space outside the body).
  // - Where it overlaps neither, it lies wholly where the faces moved
  //   through: it is what the old cell of its sides nearest to it (middle to
  //   middle) is. On a reported plate (mitcad#5411) each pocket corner's
  //   narrow flat face between a side wall and a rounding it runs smoothly
  //   into leaves, between itself and the rounding's surface continued, a
  //   sliver of pocket narrower than the offset; it has the sides of the
  //   corner's material beyond the rounding too, and was left as material, so
  //   the flat face was lost and the rounding carried on past its edge.
  struct Decision {
    bool region;
    std::string how;
  };
  const auto middle_of = [](const TopoDS_Shape& solid) {
    GProp_GProps props;
    BRepGProp::VolumeProperties(solid, props);
    return props.CentreOfMass();
  };
  const auto decide = [&](const TopoDS_Shape& placed_cell, const Sides& sides, Kind kind,
                          const std::vector<ShapePtr>& regions_of_kind) {
    TopoDS_Shape cell = placed_cell;
    if (how.motion) {
      BRepBuilderAPI_Transform back(placed_cell, how.motion->Inverted(), true);
      if (!back.IsDone()) {
        return Decision{false, "it cannot be taken back by the motion"};
      }
      cell = back.Shape();
    }
    const auto [volume, precise] = piece_volume(cell);
    if (!(volume > 0.0)) {
      return Decision{false, "it has no volume"};
    }
    char text[240];
    double in_region = 0.0;
    for (const ShapePtr& region : regions_of_kind) {
      if (const std::optional<double> inside = volume_inside(*region, cell, precise)) {
        in_region += *inside;
      }
      if (in_region > kMixed * volume) {
        std::snprintf(text, sizeof text, "overlapping it, %.6f of it in it", in_region / volume);
        return Decision{true, text};
      }
    }
    double in_other = 0.0;
    for (const OldCell& old : old_cells) {
      if (old.kind != Kind::other || old.sides != sides) {
        continue;
      }
      if (const std::optional<double> inside = volume_inside(Shape(old.solid), cell, precise)) {
        in_other += *inside;
      }
      if (in_other > kMixed * volume) {
        std::snprintf(text, sizeof text,
                      "overlapping a region away from the moved faces, %.6f of it in that, %.6f in the region it "
                      "would be",
                      in_other / volume, in_region / volume);
        return Decision{false, text};
      }
    }
    const gp_Pnt middle = middle_of(cell);
    double to_region = std::numeric_limits<double>::infinity();
    double to_other = std::numeric_limits<double>::infinity();
    for (const OldCell& old : old_cells) {
      if (old.sides != sides || (old.kind != kind && old.kind != Kind::other)) {
        continue;
      }
      const double distance = middle_of(old.solid).Distance(middle);
      double& nearest = old.kind == kind ? to_region : to_other;
      nearest = std::min(nearest, distance);
    }
    std::snprintf(text, sizeof text,
                  "overlapping neither it nor a region away from the moved faces, its middle %.6f mm from the "
                  "middle of a cell of it, %.6f mm from one away from the moved faces",
                  to_region, to_other);
    return Decision{to_region < to_other, text};
  };
  if (shell_tracing()) {
    for (const Sides& sides : hollow_sides) {
      shell_trace("region of moved faces: a hollow's sides " + sides_text(sides));
    }
    for (const Sides& sides : part_sides) {
      shell_trace("region of moved faces: a part's sides " + sides_text(sides));
    }
  }
  for (const Sides& sides : hollow_sides) {
    if (part_sides.count(sides) > 0) {
      throw std::runtime_error("the regions the moved faces enclose cannot be told apart by their sides");
    }
  }

  // The regions at the faces' new place: the cells of the moved surfaces
  // there and the walls on the sides of a region.
  std::vector<TopoDS_Face> placed;
  for (const std::optional<TopoDS_Face>& face : new_faces) {
    if (face) {
      placed.push_back(*face);
    }
  }
  for (const Sheet& wall : walls) {
    placed.push_back(wall.extended);
  }
  BOPAlgo_MakerVolume moved_cells;
  divide(moved_cells, placed);
  std::vector<ShapeMap> new_images(moved.size());
  for (std::size_t s = 0; s < moved.size(); ++s) {
    if (!new_faces[s]) {
      continue;
    }
    for (const TopoDS_Shape& image : images_in(moved_cells, *new_faces[s])) {
      new_images[s].Add(image);
    }
  }
  const std::vector<ShapeMap> moved_walls = images_of(moved_cells, walls);
  std::vector<ShapePtr> new_hollows;
  std::vector<ShapePtr> new_parts;
  for (TopExp_Explorer it(moved_cells.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
    const std::optional<gp_Pnt> p = point_in(it.Current());
    if (!p) {
      continue;
    }
    const Sides sides = sides_of(*p, new_sides);
    const bool shared = shared_sides.count(sides) > 0;
    // (How a cell of shared sides was told; traced with the cell.)
    std::string told;
    bool hollow = hollow_sides.count(sides) > 0;
    if (hollow && shared) {
      const Decision decision = decide(it.Current(), sides, Kind::hollow, hollows);
      hollow = decision.region;
      told = decision.how;
    }
    bool part = !hollow && part_sides.count(sides) > 0;
    if (part && shared) {
      const Decision decision = decide(it.Current(), sides, Kind::part, parts);
      part = decision.region;
      told = decision.how;
    }
    if (hollow) {
      new_hollows.push_back(named_cell(it.Current(), moved_walls, &new_images));
    } else if (part) {
      new_parts.push_back(named_cell(it.Current(), moved_walls, &new_images));
    }
    if (shell_tracing() && shared && !hollow && !part) {
      char text[160];
      std::snprintf(text, sizeof text, "volume %.6f, a point in it (%.4f, %.4f, %.4f), ", volume_of(it.Current()),
                    p->X(), p->Y(), p->Z());
      shell_trace(std::string("region of moved faces: a region at the new place left: its sides are also those of "
                              "a region away from the moved faces, and it is not the region it would be (") +
                  told + "), " + text + "sides " + sides_text(sides) + ", " + box_text(it.Current()));
    }
    if (shell_tracing() && (hollow || part)) {
      char text[160];
      std::snprintf(text, sizeof text, "volume %.6f, a point in it (%.4f, %.4f, %.4f), ", volume_of(it.Current()),
                    p->X(), p->Y(), p->Z());
      shell_trace(std::string("region of moved faces: a region at the new place, ") +
                  (hollow ? "a hollow, cut" : "a part, joined") + (shared ? " (" + told + ")" : std::string()) +
                  ", " + text + "sides " + sides_text(sides) + ", " + box_text(it.Current()));
    }
  }

  timed.ended("the regions at the new place", static_cast<int>(new_hollows.size() + new_parts.size()), "taken");

  // The old regions taken out (the hollows filled, the parts removed), the
  // new ones put in.
  const char* failure = "the moved faces could not be joined to the rest of the body at their new place";
  ShapePtr result = std::make_shared<Shape>(body);
  int booleans = 0;
  if (!hollows.empty()) {
    ++booleans;
    result = apply(BRepAlgoAPI_Fuse(), *result, hollows, failure);
  }
  if (!parts.empty()) {
    ++booleans;
    result = apply(BRepAlgoAPI_Cut(), *result, parts, failure);
  }
  if (!new_parts.empty()) {
    ++booleans;
    result = apply(BRepAlgoAPI_Fuse(), *result, new_parts, failure);
  }
  if (!new_hollows.empty()) {
    ++booleans;
    result = apply(BRepAlgoAPI_Cut(), *result, new_hollows, failure);
  }
  timed.ended("the body changed by the regions", booleans, "boolean operations");
  if (solid_count(result->occt()) == 0) {
    throw std::runtime_error("moving the faces leaves no body");
  }
  if (solid_count(result->occt()) > std::max(1, solid_count(body.occt()))) {
    throw std::runtime_error("moving the faces would split the body");
  }
  FaceNamer namer(result->occt());
  for (int i = 0; i < result->face_count(); ++i) {
    const NameList& names = result->face_names(i);
    if (names.empty()) {
      namer.add(result->face(i), face_name(feature, "step", first));
    } else {
      namer.add(result->face(i), names, -1);
    }
  }
  namer.finish();
  result = namer.shape();
  timed.ended("named");
  // With the shell trace on (mitcad#5411): how many faces of the result
  // carry each surface's first name, and their area; the result itself
  // with MITCAD_SHELL_DUMP.
  if (shell_tracing()) {
    const auto carried = [&](const char* what, std::size_t index, const Sheet& sheet) {
      if (sheet.names.empty()) {
        return;
      }
      const std::vector<int> found = result->find_faces(sheet.names.front());
      double area = 0.0;
      for (const int f : found) {
        area += face_area(result->face(f));
      }
      char text[80];
      std::snprintf(text, sizeof text, " faces of the result, area %.4f", area);
      shell_trace("region of moved faces: " + std::string(what) + " " + std::to_string(index) + " (" +
                  sheet.names.front() + ") in " + std::to_string(found.size()) + text);
    };
    for (std::size_t s = 0; s < moved.size(); ++s) {
      carried("moved surface", s, moved[s]);
    }
    for (std::size_t w = 0; w < walls.size(); ++w) {
      carried("wall", w, walls[w]);
    }
    // Each face of the body whose first name no face of the result
    // carries: whether it was a moved face, a wall's (and then the names of
    // the result's faces on that wall's surface: renamed or gone) or a face
    // away from the moved ones.
    int lost = 0;
    for (int i = 0; i < body.face_count() && lost < 40; ++i) {
      const NameList& names = body.face_names(i);
      if (names.empty() || !result->find_faces(names.front()).empty()) {
        continue;
      }
      ++lost;
      std::string where = "a face away from the moved ones";
      if (sources.count(i) > 0) {
        where = "a moved face";
      }
      for (std::size_t w = 0; w < walls.size(); ++w) {
        if (std::find(walls[w].faces.begin(), walls[w].faces.end(), i) == walls[w].faces.end()) {
          continue;
        }
        where = "on wall " + std::to_string(w) + ", the result's faces on its surface:";
        int listed = 0;
        for (int r = 0; r < result->face_count() && listed < 6; ++r) {
          if (!whole_on(result->face(r), walls[w].extended)) {
            continue;
          }
          const NameList& on = result->face_names(r);
          char area[48];
          std::snprintf(area, sizeof area, " (area %.4f)", face_area(result->face(r)));
          where += " " + (on.empty() ? std::string("unnamed") : on.front()) + area;
          ++listed;
        }
        if (listed == 0) {
          where += " none";
        }
      }
      char area[48];
      std::snprintf(area, sizeof area, ", area %.4f, ", face_area(body.face(i)));
      shell_trace("region of moved faces: a name not in the result: " + names.front() + area +
                  box_text(body.face(i)) + ", " + where);
    }
    shell_dump("faces moved through regions", result->occt());
  }
  require_valid(result->occt(), "moving the faces");
  // Nothing of the moved faces stays where they were: a region that the
  // faces around close only in part (a slanted wall whose neighbours'
  // planes cross it far from its edges) would leave a piece of the face
  // unmoved.
  for (std::size_t s = 0; s < moved.size(); ++s) {
    for (int i = 0; i < result->face_count(); ++i) {
      if (whole_on(result->face(i), moved[s].extended) &&
          !(new_faces[s] && whole_on(result->face(i), *new_faces[s]))) {
        throw std::runtime_error("the faces around the moved faces do not close the regions they move through: a "
                                 "part of a moved face would stay where it was");
      }
    }
  }
  timed.ended("checked");
  return result;
}

// A feature trimmed by the body past the edge where the face it stands on
// runs smoothly into the next face (mitcad#5843; replace.hpp).

namespace {

// How near a face must lie to the plane past the foot to be on it (mm).
constexpr double kOnFloor = 1.0e-6;

// The direction out of the feature's foot into the body: the foot faces'
// normals at points inside them, each turned to point out of the part's
// material, added up. Null where they add up to nothing.
std::optional<gp_Dir> into_body(const Shape& part, const std::vector<int>& foot) {
  gp_Vec sum(0.0, 0.0, 0.0);
  for (const int f : foot) {
    const TopoDS_Face& face = part.face(f);
    try {
      double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
      BRepTools::UVBounds(face, u0, u1, v0, v1);
      BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
      const BRepAdaptor_Surface surface(face);
      const double step = std::max(1.0e-4, 10.0 * BRep_Tool::Tolerance(face));
      BRepClass3d_SolidClassifier in_part(part.occt());
      constexpr int cells = 5;
      for (int a = 0; a < cells; ++a) {
        for (int b = 0; b < cells; ++b) {
          const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / cells, v0 + (v1 - v0) * (b + 0.5) / cells);
          if (inside.Perform(uv) != TopAbs_IN) {
            continue;
          }
          gp_Pnt p;
          gp_Vec du;
          gp_Vec dv;
          surface.D1(uv.X(), uv.Y(), p, du, dv);
          gp_Vec normal = du.Crossed(dv);
          if (normal.Magnitude() < 1.0e-12) {
            continue;
          }
          normal.Normalize();
          // Out of the material, whichever way the face is oriented.
          in_part.Perform(p.Translated(normal * step), Precision::Confusion());
          if (in_part.State() == TopAbs_IN) {
            normal.Reverse();
          }
          sum += normal;
        }
      }
    } catch (const Standard_Failure&) {
      continue;
    }
  }
  if (!(sum.Magnitude() > 1.0e-9)) {
    return std::nullopt;
  }
  return gp_Dir(sum);
}

// The least and the greatest level of the shape along the direction (its
// box's corners).
std::pair<double, double> levels_along(const TopoDS_Shape& shape, const gp_Dir& direction) {
  const Bnd_Box box = box_of(shape);
  if (box.IsVoid()) {
    return {0.0, 0.0};
  }
  double x[2] = {0.0, 0.0};
  double y[2] = {0.0, 0.0};
  double z[2] = {0.0, 0.0};
  box.Get(x[0], y[0], z[0], x[1], y[1], z[1]);
  double low = std::numeric_limits<double>::infinity();
  double high = -std::numeric_limits<double>::infinity();
  for (const double cx : x) {
    for (const double cy : y) {
      for (const double cz : z) {
        const double level = cx * direction.X() + cy * direction.Y() + cz * direction.Z();
        low = std::min(low, level);
        high = std::max(high, level);
      }
    }
  }
  return {low, high};
}

// Points inside the solid, on a grid through its box.
std::vector<gp_Pnt> points_inside(const TopoDS_Shape& solid) {
  std::vector<gp_Pnt> found;
  const Bnd_Box box = box_of(solid);
  if (box.IsVoid()) {
    return found;
  }
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  box.Get(x0, y0, z0, x1, y1, z1);
  constexpr int n = 7;
  for (int i = 0; i < n; ++i) {
    for (int j = 0; j < n; ++j) {
      for (int k = 0; k < n; ++k) {
        const gp_Pnt p(x0 + (x1 - x0) * (i + 0.5) / n, y0 + (y1 - y0) * (j + 0.5) / n,
                       z0 + (z1 - z0) * (k + 0.5) / n);
        BRepClass3d_SolidClassifier classifier(solid, p, Precision::Confusion());
        if (classifier.State() == TopAbs_IN) {
          found.push_back(p);
        }
      }
    }
  }
  return found;
}

// Whether the shape has a face on the plane.
bool has_face_on(const TopoDS_Shape& shape, const gp_Pln& plane) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const std::optional<gp_Pln> own = face_plane(TopoDS::Face(f.Current()));
    if (own && own->Axis().Direction().IsParallel(plane.Axis().Direction(), 1.0e-9) &&
        plane.Distance(own->Location()) <= kOnFloor) {
      return true;
    }
  }
  return false;
}

// feature_trimmed_by_body for one feature split off the body.
ShapePtr trimmed_feature(const Shape& body, const FeatureRegion& region, const std::vector<int>& chosen,
                         const PartFaceMotion& move, const std::string& feature) {
  const Shape& part = *region.added;
  // The feature's foot: its faces on the body's faces (they carry no
  // names).
  std::vector<int> foot;
  for (int i = 0; i < part.face_count(); ++i) {
    if (part.face_names(i).empty()) {
      foot.push_back(i);
    }
  }
  if (foot.empty()) {
    throw NotAFeature("the feature stands on no face of the body");
  }
  const auto chosen_name = [&](const NameList& names) {
    for (const int f : chosen) {
      for (const std::string& name : body.face_names(f)) {
        if (face_matches(names, name)) {
          return true;
        }
      }
    }
    return false;
  };
  for (const int f : chosen) {
    bool found = false;
    for (int i = 0; i < part.face_count() && !found; ++i) {
      for (const std::string& name : body.face_names(f)) {
        found = found || face_matches(part.face_names(i), name);
      }
    }
    if (!found) {
      throw NotAFeature("the moved faces are not all faces of the feature");
    }
  }
  const std::optional<gp_Dir> down = into_body(part, foot);
  if (!down) {
    throw std::runtime_error("the feature's foot faces no way into the body");
  }
  // The planes past the foot tried: just past its deepest point, then
  // further down, down past the whole body.
  TopoDS_Compound feet;
  BRep_Builder builder;
  builder.MakeCompound(feet);
  for (const int f : foot) {
    builder.Add(feet, part.face(f));
  }
  const double deepest = levels_along(feet, *down).second;
  const double bottom = levels_along(body.occt(), *down).second;
  const double gap = std::max(0.01, 0.02 * diagonal(box_of(part.occt())));
  std::vector<double> levels{deepest + gap};
  if (bottom > deepest + gap) {
    levels.push_back(deepest + gap + 0.5 * (bottom - deepest));
    levels.push_back(bottom + gap);
  }
  // The feature as it was: the part of the column that holds it is the
  // feature's.
  const std::vector<gp_Pnt> held = points_inside(part.occt());
  if (held.empty()) {
    throw std::runtime_error("the feature holds no material");
  }
  const ShapePtr unnamed_base = std::make_shared<Shape>(region.base->occt());
  Bnd_Box around = box_of(body.occt());
  around.Add(box_of(part.occt()));
  const std::string first = primary_name(body, chosen.front());
  const std::string floor_name = face_name(feature, "trim", first);
  for (const double level : levels) {
    throw_if_cancelled();
    const gp_Pln past(gp_Pnt(0.0, 0.0, 0.0).Translated(gp_Vec(*down) * level), *down);
    const ShapePtr floor_face = std::make_shared<Shape>(plane_face(past, around));
    // The column: the feature with its foot replaced by the plane, the faces
    // around the foot continued down to it.
    const ShapePtr column0 = replace_by_slab(part, foot, Tool::of_body(floor_face), floor_name, false);
    // The moved faces in it: by their names, and the pieces of their
    // surfaces below them that took no name.
    std::vector<int> in;
    for (int i = 0; i < column0->face_count(); ++i) {
      if (chosen_name(column0->face_names(i))) {
        in.push_back(i);
      }
    }
    if (in.empty()) {
      throw std::runtime_error("the moved faces are not in the feature's column");
    }
    const std::size_t named_in = in.size();
    for (int i = 0; i < column0->face_count(); ++i) {
      if (!column0->face_names(i).empty()) {
        continue;
      }
      for (std::size_t k = 0; k < named_in; ++k) {
        if (lies_on(column0->face(i), column0->face(in[k]))) {
          in.push_back(i);
          break;
        }
      }
    }
    const ShapePtr column = move(*column0, in);
    // Of the column, the parts outside the rest of the body that hold the
    // feature as it was.
    const ShapePtr outside = apply(BRepAlgoAPI_Cut(), *column, {unnamed_base},
                                   "the moved feature could not be trimmed by the body");
    bool reaches = false;
    std::vector<Shape::NamedFace> named;
    TopoDS_Compound kept;
    builder.MakeCompound(kept);
    int pieces = 0;
    for (TopExp_Explorer s(outside->occt(), TopAbs_SOLID); s.More(); s.Next()) {
      const TopoDS_Shape& solid = s.Current();
      BRepClass3d_SolidClassifier classifier(solid);
      const bool holds = std::any_of(held.begin(), held.end(), [&](const gp_Pnt& p) {
        classifier.Perform(p, Precision::Confusion());
        return classifier.State() == TopAbs_IN;
      });
      if (!holds) {
        continue;
      }
      if (has_face_on(solid, past)) {
        reaches = true;
        break;
      }
      builder.Add(kept, solid);
      ++pieces;
      for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
        const int index = outside->face_index(f.Current());
        named.push_back({TopoDS::Face(f.Current()), index >= 0 ? outside->face_names(index) : NameList{}});
      }
    }
    if (reaches) {
      // Not closed by the body's faces down to this plane.
      continue;
    }
    if (pieces == 0) {
      throw std::runtime_error("the moved feature would not hold its own material");
    }
    const ShapePtr trimmed = std::make_shared<Shape>(kept, named);
    return feature_joined(body, region, trimmed, nullptr, chosen, chosen.front(), feature);
  }
  throw std::runtime_error("the moved feature would reach past the edge of the body: no face of the body ends it "
                           "below");
}

} // namespace

ShapePtr feature_trimmed_by_body(const Shape& body, const std::vector<int>& chosen, const PartFaceMotion& move,
                                 const std::string& feature) {
  if (chosen.empty()) {
    throw std::invalid_argument("there are no faces to move");
  }
  std::exception_ptr reason;
  for (const std::vector<int>& faces : features_moving_with(body, chosen)) {
    FeatureRegion region;
    try {
      region = feature_region(body, faces);
    } catch (const NotAFeature&) {
      continue;
    }
    // A boss: a pocket's hollow has no foot to trim.
    if (!region.added || region.removed) {
      continue;
    }
    try {
      return trimmed_feature(body, region, chosen, move, feature);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::bad_alloc&) {
      throw;
    } catch (const std::exception&) {
      if (!reason) {
        reason = std::current_exception();
      }
    }
  }
  if (reason) {
    std::rethrow_exception(reason);
  }
  throw NotAFeature("the moved faces end no feature standing on the body");
}

} // namespace mitcad::geometry::detail
