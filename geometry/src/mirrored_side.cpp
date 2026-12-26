// SPDX-License-Identifier: MIT
#include "mirrored_side.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <iterator>
#include <limits>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <Precision.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "canonical.hpp"
#include "history.hpp"
#include "mitcad/geometry/transform.hpp"
#include "sweep.hpp"

namespace mitcad::geometry::detail {
namespace {

// How far ahead a target must lie to be reached (mm), as `reach` has it.
constexpr double kAhead = 1.0e-6;

// Where the line through the point along `along` crosses the plane.
gp_Pnt carried_onto(const gp_Pln& plane, const gp_Pnt& point, const gp_Dir& along) {
  const gp_Vec normal(plane.Axis().Direction());
  return point.Translated(gp_Vec(along) *
                          (gp_Vec(point, plane.Location()).Dot(normal) / normal.Dot(gp_Vec(along))));
}

// The corners of the profile's bounds, carried onto the start.
std::vector<gp_Pnt> corners_on(const gp_Pln& start, const gp_Dir& along, const Bnd_Box& profile) {
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  profile.Get(x0, y0, z0, x1, y1, z1);
  std::vector<gp_Pnt> points;
  for (int i = 0; i < 8; ++i) {
    points.push_back(carried_onto(
        start, gp_Pnt((i & 1) != 0 ? x1 : x0, (i & 2) != 0 ? y1 : y0, (i & 4) != 0 ? z1 : z0), along));
  }
  return points;
}

// How far the plane lies ahead of the point along `along`; `normal` and
// `slope` are the plane's normal and its component along `along`.
double ahead(const gp_Pln& plane, const gp_Vec& normal, double slope, const gp_Pnt& point) {
  return gp_Vec(point, plane.Location()).Dot(normal) / slope;
}

// Whether the target lies wholly behind the start and is reached the other
// way.
bool behind(const Target& target, const gp_Dir& along, const std::vector<gp_Pnt>& start) {
  // (Where the object itself lies: a positive offset past the start would
  // send the extrusion away from it.)
  Target object = target;
  object.offset = 0.0;
  if (!is_planar_target(object)) {
    Bnd_Box bounds;
    for (const gp_Pnt& point : start) {
      bounds.Add(point);
    }
    return lies_behind(object, along, bounds) && !lies_behind(object, along.Reversed(), bounds);
  }
  const gp_Pln plane = target_plane(object, along);
  const gp_Vec normal(plane.Axis().Direction());
  const double slope = normal.Dot(gp_Vec(along));
  if (slope < 1.0e-9) {
    return false;
  }
  double nearest = std::numeric_limits<double>::infinity();
  double farthest = -std::numeric_limits<double>::infinity();
  for (const gp_Pnt& point : start) {
    const double distance = ahead(plane, normal, slope, point);
    nearest = std::min(nearest, distance);
    farthest = std::max(farthest, distance);
  }
  return farthest <= kAhead && nearest < -kAhead;
}

} // namespace

MirroredEnd mirrored_end(const Target& target, const gp_Pln& start, const gp_Dir& along, const Bnd_Box& profile) {
  const gp_Vec start_normal(start.Axis().Direction());
  if (std::abs(start_normal.Dot(gp_Vec(along))) < 1.0e-6) {
    throw std::invalid_argument("the start plane is parallel to the extrusion direction");
  }
  const std::vector<gp_Pnt> points = corners_on(start, along, profile);
  MirroredEnd end;
  end.along = behind(target, along, points) ? along.Reversed() : along;
  if (!is_planar_target(target)) {
    return end;
  }
  const gp_Pln plane = target_plane(target, end.along);
  const gp_Vec normal(plane.Axis().Direction());
  const double slope = normal.Dot(gp_Vec(end.along));
  if (slope < 1.0e-9) {
    // (The sweep of side one says that it runs parallel to the plane.)
    return end;
  }
  double extent = 0.0;
  gp_XYZ middle;
  for (const gp_Pnt& point : points) {
    extent = std::max(extent, point.Distance(points.front()));
    middle += point.XYZ() / static_cast<double>(points.size());
  }
  // Parallel within the modelling tolerance over the profile, as
  // `even_reach` has it.
  if (normal.Crossed(start_normal).Magnitude() * extent <= slope * Precision::Confusion()) {
    const double distance = ahead(plane, normal, slope, gp_Pnt(middle));
    if (distance <= kAhead) {
      throw std::invalid_argument(distance >= -kAhead
                                      ? "the target lies where the sweep starts, which leaves it no length"
                                      : "the target lies behind the start of the sweep");
    }
    end.distance = distance;
    return end;
  }
  // The mirroring takes x to x - 2 ((x - o) . s / (d . s)) d (s the start's
  // normal through o, d the direction), so a plane with the normal n to the
  // one with the normal n - 2 (n . d / (d . s)) s through its point's image.
  const gp_Pnt on_start = carried_onto(start, plane.Location(), end.along);
  Target image;
  image.kind = Target::Kind::Plane;
  image.plane = gp_Pln(on_start.Translated(gp_Vec(plane.Location(), on_start)),
                       gp_Dir(normal - start_normal * (2.0 * slope / start_normal.Dot(gp_Vec(end.along)))));
  end.target = image;
  return end;
}

ShapePtr mirrored_side(const Shape& side, const gp_Pln& start, const gp_Dir& along, const NameList& far,
                       const NameList& other_far) {
  const gp_XYZ s = start.Axis().Direction().XYZ();
  const gp_XYZ d = along.XYZ();
  const double across = d.Dot(s);
  const double shift = 2.0 * start.Location().XYZ().Dot(s) / across;
  Affine mirror;
  for (std::size_t r = 0; r < 3; ++r) {
    const double way = d.Coord(static_cast<int>(r) + 1);
    for (std::size_t c = 0; c < 3; ++c) {
      mirror.linear[r][c] = (r == c ? 1.0 : 0.0) - 2.0 * way * s.Coord(static_cast<int>(c) + 1) / across;
    }
    mirror.translation[r] = shift * way;
  }
  // Each face under a name of its own on the way: a name that several faces
  // of an unfinished side share would come back numbered.
  std::vector<Shape::NamedFace> numbered;
  for (int i = 0; i < side.face_count(); ++i) {
    numbered.push_back({side.face(i), {std::to_string(i)}});
  }
  const Shape source(side.occt(), numbered);
  ShapePtr image = transform_shape(source, mirror);
  // Along a direction off the start's normal the mapping is no reflection
  // and may leave B-splines: its planes, cylinders and cones back.
  if (std::abs(std::abs(across) - 1.0) > 1.0e-12) {
    if (ShapePtr analytic = canonical_dressup(source, *image)) {
      image = std::move(analytic);
    }
  }
  FaceNamer namer(image->occt());
  for (int i = 0; i < image->face_count(); ++i) {
    for (const std::string& number : image->face_names(i)) {
      for (const std::string& name : side.face_names(std::stoi(number))) {
        const auto at = std::find(far.begin(), far.end(), name);
        const auto place = static_cast<std::size_t>(std::distance(far.begin(), at));
        namer.add(image->face(i), place < other_far.size() ? other_far[place] : name);
      }
    }
  }
  return namer.shape();
}

} // namespace mitcad::geometry::detail
