// SPDX-License-Identifier: MIT
#include "exact_pipe_sides.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Cone.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Torus.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "canonical.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

constexpr double kFullTurn = 6.28318530717958647692;

// How far (radians) a profile curve's axis or direction may turn from the
// one a piece of the path takes it along and still count as along it or
// square to it: the carried frames' own error (spine.cpp carried_mode fits
// them within a millionth of a radian). A side farther off is checked
// against its extrusion or revolution surface instead.
constexpr double kAngular = 1.0e-6;

std::string names_text(const NameList& names) {
  std::string text = "[";
  for (std::size_t i = 0; i < names.size(); ++i) {
    if (i > 0) {
      text += ", ";
    }
    text += names[i];
  }
  return text + "]";
}

// The surface a profile edge sweeps along one piece of the path, how a side
// on it closes round itself where the edge is closed, and its kind in words.
struct Candidate {
  occ::handle<Geom_Surface> surface;
  Around around = Around::None;
  const char* kind = "";
};

// The unit vector of `v` square to `axis`; none where `v` runs along it.
std::optional<gp_Dir> square_to(const gp_Vec& v, const gp_Dir& axis) {
  const gp_Vec off = v - gp_Vec(axis) * v.Dot(gp_Vec(axis));
  if (off.Magnitude() <= Precision::Confusion()) {
    return std::nullopt;
  }
  return gp_Dir(off);
}

// Along a straight piece of the path running along `along`: the surface the
// curve (global coordinates, from `first` to `last`, at the piece's start)
// sweeps moved straight along it. A circle square to the piece: its
// cylinder, the seam opposite the edge's middle; a line: the plane through
// it along the piece; else the curve's extrusion surface. None for a line
// along the piece.
std::optional<Candidate> along_line(const occ::handle<Geom_Curve>& curve, double first, double last,
                                    const gp_Dir& along) {
  const GeomAdaptor_Curve adaptor(curve, first, last);
  const gp_Pnt middle = adaptor.Value(0.5 * (first + last));
  if (adaptor.GetType() == GeomAbs_Line) {
    const gp_Vec normal = gp_Vec(adaptor.Line().Direction()).Crossed(gp_Vec(along));
    if (normal.Magnitude() <= kAngular) {
      return std::nullopt;
    }
    return Candidate{new Geom_Plane(gp_Pln(middle, gp_Dir(normal))), Around::None, "plane"};
  }
  if (adaptor.GetType() == GeomAbs_Circle) {
    const gp_Circ circle = adaptor.Circle();
    if (circle.Axis().Direction().IsParallel(along, kAngular)) {
      gp_Dir x = circle.XAxis().Direction();
      if (const std::optional<gp_Dir> out = square_to(gp_Vec(circle.Location(), middle), along)) {
        x = out->Reversed();
      }
      return Candidate{new Geom_CylindricalSurface(gp_Ax3(circle.Location(), along, x), circle.Radius()), Around::U,
                       "cylinder"};
    }
  }
  return Candidate{new Geom_SurfaceOfLinearExtrusion(curve, along), Around::U, "extrusion surface"};
}

// Along a circular piece of the path on `arc` (its axis turned the way the
// path runs round it), from `start` to its middle `middle`: the surface the
// curve (global coordinates, from `first` to `last`, at the piece's start)
// sweeps turned about the arc's axis. A circle in a plane through the axis
// farther from it than its radius: its torus; a line along the axis, square
// to it or crossing it: a cylinder, plane or cone; else the curve's surface
// of revolution. Each with its seam opposite the piece's middle, through
// none of the side.
std::optional<Candidate> along_arc(const occ::handle<Geom_Curve>& curve, double first, double last,
                                   const gp_Circ& arc, const gp_Pnt& start, const gp_Pnt& middle, double tolerance) {
  const gp_Ax1 axis = arc.Axis();
  const gp_Dir a = axis.Direction();
  const gp_Pnt o = axis.Location();
  const std::optional<gp_Dir> to_middle = square_to(gp_Vec(o, middle), a);
  const std::optional<gp_Dir> to_start = square_to(gp_Vec(o, start), a);
  if (!to_middle || !to_start) {
    return std::nullopt;
  }
  const gp_Dir seam = to_middle->Reversed();
  const gp_Lin axis_line(axis);
  const auto foot = [&](const gp_Pnt& p) { return o.Translated(gp_Vec(a) * gp_Vec(o, p).Dot(gp_Vec(a))); };
  const GeomAdaptor_Curve adaptor(curve, first, last);
  if (adaptor.GetType() == GeomAbs_Line) {
    const gp_Lin line = adaptor.Line();
    const gp_Dir l = line.Direction();
    const gp_Pnt p = adaptor.Value(0.5 * (first + last));
    if (l.IsParallel(a, kAngular)) {
      const double radius = axis_line.Distance(p);
      if (radius <= Precision::Confusion()) {
        return std::nullopt;
      }
      return Candidate{new Geom_CylindricalSurface(gp_Ax3(o, a, seam), radius), Around::None, "cylinder"};
    }
    if (l.IsNormal(a, kAngular)) {
      return Candidate{new Geom_Plane(gp_Pln(p, a)), Around::None, "plane"};
    }
    const gp_Pnt base = foot(p);
    const double radius = base.Distance(p);
    if (line.Distance(axis_line) <= tolerance && radius > Precision::Confusion()) {
      // The cone through the line about the axis: its radius `radius` at
      // the line's middle, widening by `widening` as it rises by `rise`
      // along `up` (the axis turned the way the cone widens: a half-angle
      // between 0 and a right angle, as the kernel's own cones have).
      const gp_Vec radial = gp_Vec(base, p).Divided(radius);
      double rise = gp_Vec(l).Dot(gp_Vec(a));
      double widening = gp_Vec(l).Dot(radial);
      if (widening < 0.0) {
        rise = -rise;
        widening = -widening;
      }
      gp_Dir up = a;
      if (rise < 0.0) {
        up.Reverse();
        rise = -rise;
      }
      return Candidate{new Geom_ConicalSurface(gp_Cone(gp_Ax3(base, up, seam), std::atan2(widening, rise), radius)),
                       Around::None, "cone"};
    }
  } else if (adaptor.GetType() == GeomAbs_Circle) {
    const gp_Circ circle = adaptor.Circle();
    const gp_Dir n = circle.Axis().Direction();
    const gp_Pnt centre = circle.Location();
    if (n.IsNormal(a, kAngular) && std::abs(gp_Vec(o, centre).Dot(gp_Vec(n))) <= tolerance) {
      const gp_Pnt base = foot(centre);
      const double major = base.Distance(centre);
      if (major > circle.Radius() + Precision::Confusion()) {
        return Candidate{new Geom_ToroidalSurface(gp_Torus(gp_Ax3(base, a, seam), major, circle.Radius())), Around::V,
                         "torus"};
      }
    }
  }
  // The curve turned from the piece's start to the seam's side, where the
  // surface of revolution starts its turn.
  const gp_Vec from(*to_start);
  const double turn = std::atan2(from.Crossed(gp_Vec(seam)).Dot(gp_Vec(a)), from.Dot(gp_Vec(seam)));
  const occ::handle<Geom_Curve> turned = occ::down_cast<Geom_Curve>(curve->Rotated(axis, turn));
  if (turned.IsNull()) {
    return std::nullopt;
  }
  return Candidate{new Geom_SurfaceOfRevolution(turned, axis), Around::V, "surface of revolution"};
}

// The face's own surface's points over a grid of its parameter bounds
// (global coordinates).
std::vector<gp_Pnt> grid_of(const TopoDS_Face& face, int grid) {
  std::vector<gp_Pnt> points;
  TopLoc_Location location;
  const occ::handle<Geom_Surface> own = BRep_Tool::Surface(face, location);
  if (own.IsNull()) {
    return points;
  }
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  for (int i = 0; i <= grid; ++i) {
    for (int j = 0; j <= grid; ++j) {
      gp_Pnt point = own->Value(u0 + (u1 - u0) * i / grid, v0 + (v1 - v0) * j / grid);
      point.Transform(location.Transformation());
      points.push_back(point);
    }
  }
  return points;
}

// How far the points lie from `surface` at most; infinity where one does
// not project onto it.
double farthest_from(const std::vector<gp_Pnt>& points, const occ::handle<Geom_Surface>& surface) {
  double farthest = 0.0;
  for (const gp_Pnt& point : points) {
    GeomAPI_ProjectPointOnSurf projection(point, surface);
    if (projection.NbPoints() == 0) {
      return std::numeric_limits<double>::infinity();
    }
    farthest = std::max(farthest, projection.LowerDistance());
  }
  return farthest;
}

// The piece of the spine at arc length `s`.
int piece_at(const Spine& spine, double s) {
  for (int i = 0; i + 1 < spine.edge_count(); ++i) {
    if (s <= spine.edge_start(i) + spine.edge_length(i)) {
      return i;
    }
  }
  return spine.edge_count() - 1;
}

// How many edges of the face are closed on it (seams).
int seams_on(const TopoDS_Face& face) {
  std::vector<TopoDS_Edge> seams;
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    if (BRep_Tool::IsClosed(edge, face) &&
        std::none_of(seams.begin(), seams.end(), [&](const TopoDS_Edge& seen) { return seen.IsSame(edge); })) {
      seams.push_back(edge);
    }
  }
  return static_cast<int>(seams.size());
}

} // namespace

// Whether the sides left as built are named on the standard error: while
// MITCAD_SWEEP_TRACE is set (read each time, so that a test can set it
// round one sweep).
bool sweep_tracing() {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_SWEEP_TRACE") != 0 || value == nullptr) {
    return false;
  }
  const bool on = value[0] != '\0';
  std::free(value);
  return on;
#else
  const char* value = std::getenv("MITCAD_SWEEP_TRACE");
  return value != nullptr && value[0] != '\0';
#endif
}

ShapePtr exact_piece_sides(const Shape& shape, const Spine& spine, double at, const std::vector<NamedWire>& loops,
                           const PipeMode& mode, double tolerance) {
  if ((mode.kind != PipeMode::Kind::Carried && mode.kind != PipeMode::Kind::CorrectedFrenet) ||
      spine.plane_normal() || !(spine.length() > Precision::Confusion())) {
    return nullptr;
  }
  const bool trace = sweep_tracing();
  try {
    OCC_CATCH_SIGNALS
    const double length = spine.length();
    // The straight and circular pieces (less than a whole turn), and the
    // frames carried from the profile's to where each starts.
    std::vector<int> pieces;
    std::vector<double> starts;
    for (int i = 0; i < spine.edge_count(); ++i) {
      const std::optional<gp_Circ> arc = spine.edge_circle(i);
      const bool round = arc && spine.edge_length(i) < (kFullTurn - 1.0e-6) * arc->Radius();
      if (spine.edge_straight(i) || round) {
        pieces.push_back(i);
        starts.push_back(spine.edge_start(i));
      }
    }
    if (pieces.empty()) {
      return nullptr;
    }
    const double from = std::clamp(at, 0.0, length);
    const gp_Dir normal = any_normal(spine.tangent(from));
    const gp_Ax3 profile_frame(spine.point(from), spine.tangent(from), normal);
    const std::vector<gp_Ax3> frames = follow_frames(spine, from, normal, starts);
    // Within the pipe's approximation, with as much again for the frames.
    const double within = std::max(2.0 * tolerance, 1.0e-6);
    // How far past its piece's ends a side's points may lie nearest the
    // spine (those on its edges at the joints).
    const double slack = std::max(1.0e-6 * length, 10.0 * tolerance);
    std::vector<ExactSurface> sides;
    std::vector<gp_Pnt> samples; // of the spine, for the points' places on it
    std::vector<const char*> kinds;
    for (int k = 0; k < shape.face_count(); ++k) {
      const TopoDS_Face& face = shape.face(k);
      const NameList& names = shape.face_names(k);
      const GeomAbs_SurfaceType type = BRepAdaptor_Surface(face, false).GetType();
      if (type != GeomAbs_BSplineSurface && type != GeomAbs_BezierSurface) {
        continue;
      }
      // The profile edges named as the side is.
      std::vector<TopoDS_Edge> edges;
      for (const NamedWire& loop : loops) {
        for (const auto& [edge, name] : loop.edges) {
          if (std::find(names.begin(), names.end(), name) != names.end()) {
            edges.push_back(edge);
          }
        }
      }
      if (edges.empty()) {
        continue;
      }
      // The piece the side runs along: where its points lie nearest the
      // spine, all of them on one piece.
      const std::vector<gp_Pnt> points = grid_of(face, 6);
      if (points.empty()) {
        continue;
      }
      if (samples.empty()) {
        samples = spine.samples();
      }
      const gp_Pnt& middle = points[points.size() / 2];
      const int piece = piece_at(spine, spine.nearest_between(middle, spine.around_nearest(middle, samples)));
      const auto found = std::find(pieces.begin(), pieces.end(), piece);
      if (found == pieces.end()) {
        // (Along a spline piece the side keeps its B-spline surface.)
        continue;
      }
      const double lowest = spine.edge_start(piece) - slack;
      const double highest = spine.edge_start(piece) + spine.edge_length(piece) + slack;
      const bool across = std::any_of(points.begin(), points.end(), [&](const gp_Pnt& point) {
        // (Searched between the two only where they lie on both sides of an end.)
        const std::pair<double, double> ends = spine.around_nearest(point, samples);
        if (ends.first >= lowest && ends.second <= highest) {
          return false;
        }
        if (ends.second < lowest || ends.first > highest) {
          return true;
        }
        const double s = spine.nearest_between(point, ends);
        return s < lowest || s > highest;
      });
      if (across) {
        if (trace) {
          std::fprintf(stderr, "sweep-trace: side %s left as built: it runs along more than one piece of the path\n",
                       names_text(names).c_str());
        }
        continue;
      }
      const bool straight = spine.edge_straight(piece);
      gp_Trsf motion;
      motion.SetDisplacement(profile_frame, frames[static_cast<std::size_t>(found - pieces.begin())]);
      // The surface of the edge that lies nearest the side (two halves of
      // one circle sweep the same surface).
      std::optional<Candidate> best;
      double nearest = std::numeric_limits<double>::infinity();
      for (const TopoDS_Edge& edge : edges) {
        TopLoc_Location location;
        double first = 0.0;
        double last = 0.0;
        occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, location, first, last);
        if (curve.IsNull() || !(first < last)) {
          continue;
        }
        gp_Trsf placement = motion;
        placement.Multiply(location.Transformation());
        curve = occ::down_cast<Geom_Curve>(curve->Transformed(placement));
        if (curve.IsNull()) {
          continue;
        }
        const std::optional<Candidate> candidate =
            straight ? along_line(curve, first, last, spine.edge_tangent(piece, 0.0))
                     : along_arc(curve, first, last, *spine.edge_circle(piece), spine.edge_point(piece, 0.0),
                                 spine.edge_point(piece, 0.5 * spine.edge_length(piece)), within);
        if (!candidate) {
          continue;
        }
        const double off = farthest_from(points, candidate->surface);
        if (off < nearest) {
          nearest = off;
          best = candidate;
        }
      }
      if (!best || nearest > within) {
        if (trace) {
          std::fprintf(stderr,
                       "sweep-trace: side %s along piece %d of the path left as built: it lies %.3g mm from the %s "
                       "its profile edge sweeps there (%.3g allowed)\n",
                       names_text(names).c_str(), piece, nearest, best ? best->kind : "surface", within);
        }
        continue;
      }
      // A side round a closed profile edge closes on one seam round the
      // surface's u (a straight piece's) or v (a circular piece's).
      const int seams = seams_on(face);
      const Around around = seams == 0 ? Around::None : best->around;
      bool repeats = true;
      if (around == Around::U) {
        repeats = best->surface->IsUPeriodic();
      } else if (around == Around::V) {
        repeats = best->surface->IsVPeriodic();
      }
      if (seams > 1 || (seams == 1 && around == Around::None) || !repeats) {
        if (trace) {
          std::fprintf(stderr,
                       "sweep-trace: side %s along piece %d of the path left as built: it closes on %d seams, its %s "
                       "%s\n",
                       names_text(names).c_str(), piece, seams, best->kind,
                       repeats ? "on none" : "does not repeat round the profile");
        }
        continue;
      }
      if (trace) {
        std::fprintf(stderr, "sweep-trace: side %s along piece %d of the path: its %s, %.3g mm off it\n",
                     names_text(names).c_str(), piece, best->kind, nearest);
      }
      sides.push_back({k, best->surface, around});
      kinds.push_back(best->kind);
    }
    if (sides.empty()) {
      return nullptr;
    }
    // Why a conversion was refused (exact_surfaces), for the trace.
    const auto why = [](const ShapePtr& converted, const std::string& refused) {
      if (converted) {
        return std::string("the body does not check valid");
      }
      return refused.empty() ? std::string("no reason given") : refused;
    };
    std::string refused;
    ShapePtr all = exact_surfaces(shape, sides, within, &refused);
    if (all && is_valid(all->occt())) {
      return all;
    }
    if (trace) {
      std::fprintf(stderr, "sweep-trace: the sides not converted together: %s\n", why(all, refused).c_str());
    }
    // A side at a time, those that do not check valid left as built.
    ShapePtr current;
    for (std::size_t i = 0; i < sides.size(); ++i) {
      throw_if_cancelled();
      const Shape& base = current ? *current : shape;
      refused.clear();
      ShapePtr next = exact_surfaces(base, {sides[i]}, within, &refused);
      if (next && is_valid(next->occt())) {
        current = next;
      } else if (trace) {
        std::fprintf(stderr, "sweep-trace: side %s left as built: on its %s, %s\n",
                     names_text(shape.face_names(sides[i].face)).c_str(), kinds[i], why(next, refused).c_str());
      }
    }
    return current;
  } catch (const Standard_Failure& failure) {
    if (trace) {
      const char* message = failure.what();
      std::fprintf(stderr, "sweep-trace: sides left as built: the geometry kernel failed (%s)\n",
                   message != nullptr ? message : "");
    }
    return nullptr;
  }
}

} // namespace mitcad::geometry::detail
