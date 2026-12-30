// SPDX-License-Identifier: MIT
#include "mitcad/geometry/face_extrude.hpp"

#include <cmath>
#include <initializer_list>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "mirrored_side.hpp"
#include "mitcad/geometry/naming.hpp"
#include "sweep.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// How far ahead a target must lie to be reached (mm), as `detail::reach`
// has it.
constexpr double kAhead = 1.0e-6;

// Where the shapes lie along `axis`, the lowest and the highest, measured
// from the origin: by their box in a frame turned to the axis, so that a
// slanted planar face is as thin along its normal as it is.
std::pair<double, double> span_along(const std::vector<TopoDS_Shape>& shapes, const gp_Dir& axis) {
  gp_Trsf turned;
  turned.SetTransformation(gp_Ax3(gp_Pnt(0.0, 0.0, 0.0), axis));
  Bnd_Box box;
  for (const TopoDS_Shape& shape : shapes) {
    box.Add(detail::bounds_of(shape.Moved(TopLoc_Location(turned))));
  }
  if (box.IsVoid()) {
    return {0.0, 0.0};
  }
  double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return {z0, z1};
}

// Whether a one-sided extrusion of a planar face up to an object turns round
// to reach it (mitcad#6987), as one of sketch profiles does (extrude.cpp):
// the object lies wholly behind the face where the sweep along `along`
// starts (`start`, its plane's normal `normal`), and ahead of it the other
// way. The object counts where it lies itself: with its offset, one longer
// than the way back to it would send the extrusion away from it. A face or a
// body is measured across the start's plane, so that To Next, whose bodies
// all reach past that plane, never turns.
bool turns_to_target(const Target& target, const gp_Dir& along, const gp_Dir& normal, const TopoDS_Face& start) {
  if (target.kind != Target::Kind::Plane && !target.body) {
    return false;
  }
  Target object = target;
  object.offset = 0.0;
  // A plane, or a planar face continued past its edges.
  if (object.kind == Target::Kind::Plane ||
      (object.kind == Target::Kind::Face && object.extend && !detail::is_curved_face(object))) {
    const gp_Pln plane = detail::target_plane(object, along);
    const gp_Dir across = plane.Axis().Direction();
    const double slope = across.Dot(along);
    if (slope < 1.0e-9) {
      return false; // The sweep runs parallel to it.
    }
    const double level = plane.Location().XYZ().Dot(across.XYZ());
    const auto [low, high] = span_along({start}, across);
    return (level - low) / slope <= kAhead && (high - level) / slope > kAhead;
  }
  std::vector<TopoDS_Shape> shapes;
  if (object.kind == Target::Kind::Face) {
    for (const TopoDS_Face& face : detail::target_faces(object)) {
      shapes.push_back(face);
    }
  } else {
    shapes.push_back(object.body->occt());
  }
  const gp_Dir facing = normal.Dot(along) < 0.0 ? normal.Reversed() : normal;
  const auto [low, high] = span_along({start}, facing);
  const auto [near, far] = span_along(shapes, facing);
  return far - low <= kAhead && high - near > kAhead;
}

} // namespace

ShapePtr extrude_face(const Shape& body, const FaceExtrudeSpec& spec) {
  if (spec.mirrored && (!spec.target1 || spec.distance2 || spec.target2)) {
    throw std::invalid_argument("only a side up to an object is repeated on the other side");
  }
  // Two sides: a distance or a target on side two (mitcad#2033), or side
  // one mirrored (mitcad#6958).
  const bool two = spec.distance2.has_value() || spec.target2.has_value() || spec.mirrored;
  // A side's distance, when it runs to no target: > 0, or with two sides
  // any but zero (one of two may end on the other's side, mitcad#765).
  const auto check_distance = [two](const char* what, double distance) {
    if (two) {
      detail::require_finite(what, distance);
      if (distance == 0.0) {
        throw std::invalid_argument("extrude distance must not be zero");
      }
    } else {
      detail::require_positive(what, distance);
    }
  };
  const bool distance1 = !spec.target1;
  const bool distance2 = two && !spec.target2 && !spec.mirrored;
  if (distance1) {
    check_distance("extrude distance", spec.distance1);
  }
  if (distance2) {
    check_distance("extrude distance 2", *spec.distance2);
  }
  if (distance1 && distance2 && !(spec.distance1 + *spec.distance2 > 1.0e-7)) {
    throw std::invalid_argument("the two sides of the extrusion overlap: it has no length");
  }
  detail::require_finite("start offset", spec.start_offset);
  detail::require_finite("profile offset", spec.profile_offset);
  // As an extrusion's tapers: below 90 degrees by a margin (85 degrees
  // itself allowed, with rounding).
  constexpr double kMaxTaper = 85.0 * 3.14159265358979323846 / 180.0 + 1.0e-9;
  std::vector<double> tapers{spec.taper1, spec.taper2};
  // Each wall's own angle too (Taper Edges, mitcad#3910).
  for (const std::optional<WallTapers>* walls : {&spec.walls1, &spec.walls2}) {
    if (*walls) {
      for (const WallTaper& wall : **walls) {
        tapers.push_back(wall.taper);
      }
    }
  }
  for (const double taper : tapers) {
    detail::require_finite("taper angle", taper);
    if (std::abs(taper) > kMaxTaper) {
      throw std::invalid_argument("the taper angle must be between -85 and 85 degrees");
    }
  }
  const WallTapers* walls1 = spec.walls1 ? &*spec.walls1 : nullptr;
  const WallTapers* walls2 = spec.walls2 ? &*spec.walls2 : nullptr;
  return detail::run("extrude face", [&] {
    const std::vector<int> found = body.find_faces(spec.face);
    if (found.empty()) {
      throw std::invalid_argument(no_face_error(spec.face));
    }
    if (found.size() > 1) {
      throw std::invalid_argument(face_error(
          spec.face, "the face is in " + std::to_string(found.size()) + " pieces; an extrusion takes one face",
          spec.face + " names " + std::to_string(found.size()) + " faces; an extrusion takes one face"));
    }
    const TopoDS_Face& face = body.face(found.front());
    TopLoc_Location location;
    if (BRep_Tool::Surface(face, location).IsNull()) {
      const std::string why = " has no surface (a mesh body's triangles): an extrusion takes a planar face";
      throw std::invalid_argument(face_error(spec.face, "the face" + why, "face " + spec.face + why));
    }
    const BRepAdaptor_Surface surface(face);
    const bool tapered = detail::leans(spec.taper1, walls1) || (two && detail::leans(spec.taper2, walls2));
    const bool planar = surface.GetType() == GeomAbs_Plane;
    if (!planar && (!spec.direction || tapered || spec.start_offset != 0.0)) {
      const std::string why = " is not planar: an extrusion takes a planar face (a curved one only along a "
                              "direction, without a taper or a start offset)";
      throw std::invalid_argument(face_error(spec.face, "the face" + why, "face " + spec.face + why));
    }
    // Out of the material: the plane's normal as the face is oriented (a
    // curved face goes along its direction).
    const gp_Dir normal = planar ? detail::planar_normal(face, surface.Plane()) : *spec.direction;
    if (planar && spec.direction && std::abs(spec.direction->Dot(normal)) < 1.0e-6) {
      throw std::invalid_argument(face_error(spec.face, "the extrusion direction lies in the plane of the face",
                                             "the extrusion direction lies in the plane of face " + spec.face));
    }
    const gp_Dir sweep_along = spec.direction ? *spec.direction : normal;
    gp_Dir along = spec.reversed ? sweep_along.Reversed() : sweep_along;

    // The face copied, so that the prism shares nothing with the body, its
    // edges named after the body's.
    const detail::InputCopy copy(face);
    detail::SweepFace sweep{TopoDS::Face(copy.shape()), {}, {spec.key}};
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
    TopExp::MapShapes(face, TopAbs_EDGE, edges);
    for (int i = 1; i <= edges.Extent(); ++i) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
      const std::optional<std::string> name = body.name_of_edge(edge);
      const std::string key = name ? *name : std::to_string(i - 1);
      sweep.edges.emplace_back(TopoDS::Edge(copy.of(edge)), face_name(spec.feature, "side", key));
    }
    // A profile offset (mitcad#3903): the face's area grown or shrunk in its
    // plane before it is swept, as a sketch profile's; its sides named after
    // the edges they come from.
    if (spec.profile_offset != 0.0) {
      if (!planar) {
        const std::string why = " is not planar: a profile offset takes a planar face";
        throw std::invalid_argument(face_error(spec.face, "the face" + why, "face " + spec.face + why));
      }
      sweep = detail::offset_sweep_face(sweep, spec.profile_offset);
    }

    // One side goes toward its object (mitcad#6987); a curved face keeps its
    // direction, as a sketch profile's extrusion from a curved face does, and
    // so does one of a design saved before that (mitcad#7495).
    if (!two && spec.target1 && planar && !spec.direction_by_offset) {
      gp_Trsf to_start;
      to_start.SetTranslation(gp_Vec(normal) * spec.start_offset);
      if (turns_to_target(*spec.target1, along, normal, TopoDS::Face(sweep.face.Moved(TopLoc_Location(to_start))))) {
        along.Reverse();
      }
    }

    // With two sides the far cap of side one is the start and that of side
    // two the end, as an extrusion of sketch profiles names them.
    const NameList start{face_name(spec.feature, "start", spec.key)};
    const NameList end{face_name(spec.feature, "end", spec.key)};
    if (tapered || spec.target1 || spec.target2) {
      // Each side on its own from the face, tapered (mitcad#541) or up to
      // its target (mitcad#2033), as an extrusion of sketch profiles builds
      // them; with two sides the face between them is `mid(<key>)`.
      gp_Trsf to_start;
      to_start.SetTranslation(gp_Vec(normal) * spec.start_offset);
      const detail::SweepFace at_start = detail::transformed(sweep, to_start);
      const NameList mid{face_name(spec.feature, "mid", spec.key)};
      // The plane the face starts on (a planar face's).
      const auto start_plane = [&at_start, &normal] {
        return gp_Pln(BRepAdaptor_Surface(at_start.face).Plane().Location(), normal);
      };
      gp_Dir way1 = along;
      if (spec.mirrored) {
        if (!planar) {
          throw std::invalid_argument(
              face_error(spec.face, "a symmetric extrusion up to an object cannot start from a curved face",
                         "a symmetric extrusion up to an object cannot start from the curved face " + spec.face));
        }
        // Both sides by their distance to a parallel plane, or side two up
        // to a slanting plane's mirror image; else side one's solid is
        // mirrored below (mitcad#6958).
        const detail::MirroredEnd ends =
            detail::mirrored_end(*spec.target1, start_plane(), along, detail::bounds_of(at_start.face));
        if (ends.distance || ends.target) {
          FaceExtrudeSpec resolved = spec;
          resolved.mirrored = false;
          resolved.reversed = ends.along.Dot(sweep_along) < 0.0;
          if (ends.distance) {
            resolved.target1.reset();
            resolved.distance1 = *ends.distance;
          }
          resolved.distance2 = ends.distance;
          resolved.target2 = ends.target;
          return extrude_face(body, resolved);
        }
        way1 = ends.along;
      }
      // Side k's solid: up to its target, or by its distance (untapered as
      // a plain prism, which a curved face takes too).
      const auto side_solid = [&](int k, const NameList& near, const NameList& far) -> ShapePtr {
        const std::optional<Target>& target = k == 0 ? spec.target1 : spec.target2;
        const double taper = k == 0 ? spec.taper1 : spec.taper2;
        const WallTapers* walls = k == 0 ? walls1 : walls2;
        const gp_Dir way = k == 0 ? way1 : way1.Reversed();
        if (target) {
          return detail::target_side(spec.feature, at_start, *target, taper, way, near, far, walls);
        }
        const double distance = k == 0 ? spec.distance1 : *spec.distance2;
        if (!detail::leans(taper, walls)) {
          return detail::named_prism(at_start, gp_Vec(way) * distance, near, far);
        }
        return detail::distance_side(at_start, distance, taper, way, near, far, walls);
      };
      // A side ending on the other side's side (mitcad#765) has no solid of
      // its own: the other side's, a distance or up to its target, is cut
      // off where it ends, the cut face named as the short side's far cap.
      const bool short1 = two && distance1 && spec.distance1 < 0.0;
      const bool short2 = distance2 && *spec.distance2 < 0.0;
      if (short1 || short2) {
        if (!planar) {
          throw std::invalid_argument(face_error(
              spec.face, "the extrusion of a curved face takes no side that ends on the other side's side",
              "the extrusion of face " + spec.face + " takes no side that ends on the other side's side"));
        }
        const ShapePtr side = short2 ? side_solid(0, mid, start) : side_solid(1, mid, end);
        const ShapePtr past = detail::past_other_end(*side, start_plane(), short2 ? along : along.Reversed(),
                                                     short2 ? -*spec.distance2 : -spec.distance1, mid.front(),
                                                     short2 ? end : start);
        return detail::finished(*past, "the extrusion of the face");
      }
      std::vector<ShapePtr> parts;
      parts.push_back(side_solid(0, two ? mid : start, two ? start : end));
      if (spec.mirrored) {
        const ShapePtr other = detail::mirrored_side(*parts.front(), start_plane(), way1, start, end);
        parts.push_back(other);
      } else if (two) {
        parts.push_back(side_solid(1, mid, end));
      }
      const ShapePtr solid = parts.size() == 1 ? parts.front() : detail::fused(parts, "the extrusion of the face");
      return detail::finished(*solid, "the extrusion of the face");
    }
    // Untapered: both sides in one prism, from the far end of side two.
    const double low = two ? -*spec.distance2 : 0.0;
    const double length = spec.distance1 - low;
    gp_Trsf place;
    place.SetTranslation(gp_Vec(normal) * spec.start_offset + gp_Vec(along) * low);
    const ShapePtr prism = detail::named_prism(detail::transformed(sweep, place), gp_Vec(along) * length,
                                               two ? end : start, two ? start : end);
    return detail::finished(*prism, "the extrusion of the face");
  });
}

} // namespace mitcad::geometry
