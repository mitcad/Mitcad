// SPDX-License-Identifier: MIT
#include "drawing_section_path.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <stdexcept>
#include <utility>

#include <BRep_Builder.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Compound.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

namespace mitcad::geometry::section_path {
namespace {

// How far past a shape an open leg's stretch runs, mm.
constexpr double kBeyond = 1.0;

// How near a line must lie to a transition's line in the view to be its,
// and how far to each side of its middle the cut faces are looked for, mm.
constexpr double kOnTransition = 1e-3;
constexpr double kBeside = 1e-2;

analysis::Vec3 vec(const gp_XYZ& v) { return {v.X(), v.Y(), v.Z()}; }

analysis::Plane plane(const gp_Pnt& origin, const gp_Dir& normal) {
  analysis::Plane p;
  p.origin = vec(origin.XYZ());
  p.normal = vec(normal.XYZ());
  return p;
}

bool has_faces(const TopoDS_Shape& shape) { return !shape.IsNull() && TopExp_Explorer(shape, TopAbs_FACE).More(); }

// The least and the greatest distance of the shape's box from `origin`
// along `along`.
std::pair<double, double> reach(const TopoDS_Shape& shape, const gp_Pnt& origin, const gp_Dir& along) {
  const analysis::PlaneReach r = analysis::plane_reach(analysis::bounds(shape), plane(origin, along));
  return {r.min, r.max};
}

// What a leg of plane `p` takes of `shape`, within `from` to `to` along
// `along` (measured from the plane's origin) when `limited`, else of the
// whole plane; its cut faces into `cuts` with `faces`. Without `keep` only
// the cut faces: a null shape.
TopoDS_Shape leg_cut(const TopoDS_Shape& shape, const analysis::Plane& p, const gp_Dir& along, double from, double to,
                     bool limited, bool faces, bool keep, analysis::Section* cut) {
  if (!limited) {
    if (faces) {
      *cut = analysis::section(shape, p);
    }
    return keep ? analysis::clip(shape, p) : TopoDS_Shape();
  }
  if (!(to > from)) {
    return keep ? shape : TopoDS_Shape();
  }
  analysis::Strip strip;
  strip.along = vec(along.XYZ());
  strip.from = from;
  strip.to = to;
  if (faces) {
    *cut = analysis::section_within(shape, p, strip);
  }
  return keep ? analysis::clip_within(shape, p, strip) : TopoDS_Shape();
}

PathCut offset_cut(const TopoDS_Shape& shape, const DrawingSection& section, const DrawingSectionPath& path,
                   bool faces, bool keep) {
  PathCut out;
  out.kept = shape;
  if (!has_faces(shape)) {
    return out;
  }
  const auto [low, high] = reach(shape, section.origin, path.along);
  for (const DrawingSectionPath::Leg& leg : path.legs) {
    // An open end runs on across the shape.
    const double from = std::isfinite(leg.from) ? leg.from : std::min(low, leg.to) - kBeyond;
    const double to = std::isfinite(leg.to) ? leg.to : std::max(high, leg.from) + kBeyond;
    if (!(to > from) || to <= low || from >= high) {
      continue; // the leg does not reach the shape
    }
    const gp_Pnt at = section.origin.Translated(gp_Vec(section.normal) * leg.depth);
    analysis::Section cut;
    // The legs' stretches follow one another: each takes what lies in
    // front of its own plane within its own stretch, its cut faces those
    // of the shape as it was.
    if (keep) {
      out.kept = leg_cut(out.kept, plane(at, section.normal), path.along, from, to, true, false, true, nullptr);
    }
    if (faces) {
      analysis::Strip strip;
      strip.along = vec(path.along.XYZ());
      strip.from = from;
      strip.to = to;
      out.cuts.push_back(analysis::section_within(shape, plane(at, section.normal), strip));
    }
    if (keep && !has_faces(out.kept)) {
      break; // nothing left to cut
    }
  }
  return out;
}

PathCut aligned_cut(const TopoDS_Shape& shape, const DrawingSection& section, const DrawingSectionPath& path,
                    bool faces, bool keep) {
  PathCut out;
  out.kept = shape;
  if (!has_faces(shape)) {
    return out;
  }
  const gp_Vec between = gp_Vec(path.first) + gp_Vec(path.second);
  if (between.Magnitude() < 1e-9) {
    throw std::invalid_argument("an angled section's legs must not run back on each other");
  }
  // The plane between the legs through the bend axis: clip takes its normal
  // side away, so the normal towards the second leg leaves the first's side.
  const gp_Dir to_second(between);
  const TopoDS_Shape first_side = analysis::clip(shape, plane(path.bend, to_second));
  const TopoDS_Shape second_side = analysis::clip(shape, plane(path.bend, to_second.Reversed()));
  BRep_Builder builder;
  TopoDS_Compound kept;
  builder.MakeCompound(kept);
  // The first leg runs along `first` to the bend (at 0 from it).
  if (has_faces(first_side)) {
    const bool limited = std::isfinite(path.before);
    double to = 0.0;
    if (limited) {
      to = std::max(reach(first_side, path.bend, path.first).second, -path.before) + kBeyond;
    }
    analysis::Section cut;
    const TopoDS_Shape left = leg_cut(first_side, plane(path.bend, section.normal), path.first, -path.before, to,
                                      limited, faces, keep, &cut);
    if (has_faces(left)) {
      builder.Add(kept, left);
    }
    if (faces) {
      out.cuts.push_back(cut);
    }
  }
  // The second runs along `second` from the bend; what it shows is turned
  // about the bend axis into the first leg's plane, its normal onto the
  // first's.
  if (has_faces(second_side)) {
    const bool limited = std::isfinite(path.after);
    double from = 0.0;
    if (limited) {
      from = std::min(reach(second_side, path.bend, path.second).first, path.after) - kBeyond;
    }
    analysis::Section cut;
    const TopoDS_Shape left =
        leg_cut(second_side, plane(path.bend, path.normal), path.second, from, path.after, limited, faces, keep, &cut);
    const gp_Vec n2(path.normal);
    const gp_Vec n1(section.normal);
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(path.bend, path.axis), std::atan2(n2.Crossed(n1).Dot(gp_Vec(path.axis)), n2.Dot(n1)));
    const TopLoc_Location turned(turn);
    if (has_faces(left)) {
      builder.Add(kept, left.Moved(turned));
    }
    if (faces) {
      if (!cut.faces.IsNull()) {
        cut.faces = cut.faces.Moved(turned);
      }
      if (!cut.curves.IsNull()) {
        cut.curves = cut.curves.Moved(turned);
      }
      out.cuts.push_back(cut);
    }
  }
  out.kept = kept;
  return out;
}

// Whether a point of the view lies on one of the cut faces (even-odd over
// each face's loops).
bool on_cut(const std::vector<CutFace>& cuts, const Point2& p) {
  for (const CutFace& face : cuts) {
    bool inside = false;
    for (const std::vector<Point2>& loop : face) {
      const std::size_t n = loop.size();
      for (std::size_t i = 0; i < n; ++i) {
        const Point2& a = loop[i];
        const Point2& b = loop[(i + 1) % n];
        if ((a[1] > p[1]) != (b[1] > p[1])) {
          const double x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
          if (p[0] < x) {
            inside = !inside;
          }
        }
      }
    }
    if (inside) {
      return true;
    }
  }
  return false;
}

} // namespace

PathCut cut(const TopoDS_Shape& shape, const DrawingSection& section, const DrawingSectionPath& path, bool faces,
            bool keep) {
  return path.kind == DrawingSectionPath::Kind::Offset ? offset_cut(shape, section, path, faces, keep)
                                                       : aligned_cut(shape, section, path, faces, keep);
}

void drop_transition_lines(DrawnView& view, const DrawingViewSpec& spec, const std::vector<CutFace>& unhatched) {
  if (!spec.section || !spec.section_path || (view.cuts.empty() && unhatched.empty())) {
    return;
  }
  const DrawingSection& section = *spec.section;
  const DrawingSectionPath& path = *spec.section_path;
  const bool offset = path.kind == DrawingSectionPath::Kind::Offset;
  // The transitions lie across the line: at their distances along it,
  // which in the view is along `across` (the line's direction lies in the
  // view's plane, square to its direction).
  const gp_Vec along(offset ? path.along : path.first);
  const gp_Ax2 axes(gp::Origin(), spec.toward_eye, spec.x_axis);
  const Point2 across{along.Dot(gp_Vec(axes.XDirection())), along.Dot(gp_Vec(axes.YDirection()))};
  const double length = std::hypot(across[0], across[1]);
  if (length < 1e-9) {
    return;
  }
  const Point2 u{across[0] / length, across[1] / length};
  std::vector<double> at;
  if (offset) {
    const double base = gp_Vec(section.origin.XYZ()).Dot(along);
    for (std::size_t k = 0; k + 1 < path.legs.size(); ++k) {
      if (std::isfinite(path.legs[k].to)) {
        at.push_back(base + path.legs[k].to);
      }
    }
  } else {
    at.push_back(gp_Vec(path.bend.XYZ()).Dot(along));
  }
  const auto transition = [&](const DrawnCurve& c) {
    if (!c.visible || c.points.size() < 2 ||
        (c.type != DrawnCurve::Type::Line && c.type != DrawnCurve::Type::Polyline)) {
      return false;
    }
    for (const double where : at) {
      const bool lies = std::all_of(c.points.begin(), c.points.end(), [&](const Point2& p) {
        return std::abs(p[0] * u[0] + p[1] * u[1] - where) <= kOnTransition;
      });
      if (!lies) {
        continue;
      }
      const Point2& a = c.points.front();
      const Point2& b = c.points.back();
      const Point2 middle{(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0};
      const Point2 before{middle[0] - u[0] * kBeside, middle[1] - u[1] * kBeside};
      const Point2 after{middle[0] + u[0] * kBeside, middle[1] + u[1] * kBeside};
      if (on_cut(view.cuts, before) && on_cut(view.cuts, after)) {
        return true;
      }
      // Across a cross-section's faces of a shape it leaves whole
      // (mitcad#4032).
      if (on_cut(unhatched, before) && on_cut(unhatched, after)) {
        return true;
      }
    }
    return false;
  };
  view.curves.erase(std::remove_if(view.curves.begin(), view.curves.end(), transition), view.curves.end());
}

} // namespace mitcad::geometry::section_path
