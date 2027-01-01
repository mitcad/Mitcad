// SPDX-License-Identifier: MIT
// Offset of faces carrying its tangent chain (mitcad#4531; faceops.hpp,
// offset_faces_carrying_tangent): the faces joined smoothly to the chosen
// ones that run along the same direction move with them, and the roundings
// across that direction beside them are made again at their own radius. And
// the offset of a face alone with the roundings beside it made again
// (mitcad#7919; offset_faces_keeping_rounds).
#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_Surface.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Vec.hxx>

#include "carried_past.hpp"
#include "draft_rounds.hpp"
#include "face_select.hpp"
#include "mitcad/geometry/datum.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "util.hpp"

namespace mitcad::geometry {

namespace {

// How far (the sine of the angle) a face's direction may be off the chosen
// faces' common direction to run along it: 1e-5 rad, 1 um over 100 mm.
constexpr double kAlongSine = 1.0e-5;

// Whether the offset of faces is traced: MITCAD_IMPORT_TRACE, the import's
// trace, is set (as faceops.cpp's offset trace, mitcad#4443).
bool trace_on() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_IMPORT_TRACE") != 0 || value == nullptr) {
      return false;
    }
    std::free(value);
    return true;
#else
    return std::getenv("MITCAD_IMPORT_TRACE") != nullptr;
#endif
  }();
  return on;
}

void trace(const std::string& line) {
  if (trace_on()) {
    std::fprintf(stderr, "offset faces trace: carrying the tangent chain: %s\n", line.c_str());
    std::fflush(stderr);
  }
}

bool parallel(const gp_Dir& a, const gp_Dir& b) { return gp_Vec(a).Crossed(gp_Vec(b)).Magnitude() <= kAlongSine; }

bool square(const gp_Dir& normal, const gp_Dir& along) { return std::abs(normal.Dot(along)) <= kAlongSine; }

// What a face holds of a direction it runs along: the line it is ruled
// along (a cylinder's axis, an extruded side's direction, one stored as a
// B-spline surface too), or the normal every such direction is square to
// (a plane, a B-spline patch linear both ways). Neither for any other face.
struct Ruling {
  std::optional<gp_Dir> line;
  std::optional<gp_Dir> normal;
};

Ruling ruling_of(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face, false);
  switch (surface.GetType()) {
  case GeomAbs_Plane:
    return {std::nullopt, surface.Plane().Axis().Direction()};
  case GeomAbs_Cylinder:
    return {surface.Cylinder().Axis().Direction(), std::nullopt};
  case GeomAbs_SurfaceOfExtrusion:
    return {surface.Direction(), std::nullopt};
  case GeomAbs_BSplineSurface: {
    const std::vector<gp_Dir> directions = detail::bspline_extrusion_directions(face);
    if (directions.size() == 1) {
      return {directions.front(), std::nullopt};
    }
    if (directions.size() == 2 && !parallel(directions[0], directions[1])) {
      return {std::nullopt, gp_Dir(gp_Vec(directions[0]).Crossed(gp_Vec(directions[1])))};
    }
    return {};
  }
  default:
    return {};
  }
}

// Whether the face runs along the direction: ruled along it, or a plane
// through it.
bool runs_along(const TopoDS_Face& face, const gp_Dir& along) {
  const Ruling r = ruling_of(face);
  return (r.line && parallel(*r.line, along)) || (r.normal && square(*r.normal, along));
}

// The direction every chosen face runs along: the line of those ruled along
// one (all parallel), else the line two planes of them that are not
// parallel meet along, the other planes through it. None where they share
// no such direction, or where they are planes all parallel (any direction
// in them would do).
std::optional<gp_Dir> common_direction(const Shape& body, const std::vector<int>& chosen) {
  std::optional<gp_Dir> along;
  std::vector<gp_Dir> normals;
  for (const int f : chosen) {
    const Ruling r = ruling_of(body.face(f));
    if (r.line) {
      if (!along) {
        along = r.line;
      } else if (!parallel(*along, *r.line)) {
        return std::nullopt;
      }
    } else if (r.normal) {
      normals.push_back(*r.normal);
    } else {
      return std::nullopt;
    }
  }
  for (std::size_t i = 0; !along && i < normals.size(); ++i) {
    for (std::size_t j = i + 1; !along && j < normals.size(); ++j) {
      if (!parallel(normals[i], normals[j])) {
        along = gp_Dir(gp_Vec(normals[i]).Crossed(gp_Vec(normals[j])));
      }
    }
  }
  if (!along) {
    return std::nullopt;
  }
  for (const gp_Dir& normal : normals) {
    if (!square(normal, *along)) {
      return std::nullopt;
    }
  }
  return along;
}

// The faces' names, one each (the first, which finds the face).
template <class Faces>
std::vector<std::string> names_of(const Shape& body, const Faces& faces) {
  std::vector<std::string> names;
  for (const int f : faces) {
    const std::string name = detail::primary_name(body, f);
    if (name.empty()) {
      throw std::runtime_error("offset faces failed; a face of the tangent chain has no name to be moved by");
    }
    names.push_back(name);
  }
  return names;
}

// The faces of `found` (the chain and the roundings beside it,
// detail::chain_and_rounds_along's, grown from `chosen`) offset by the
// distance: the chain moved, the roundings taken away before and made again
// at their radius after.
ShapePtr offset_found(const std::string& feature, const Shape& body, const std::vector<int>& chosen,
                      const std::pair<std::set<int>, std::set<int>>& found, double distance) {
  if (found.second.empty()) {
    // No rounding to make again: the chain moves as the offset moves faces.
    return offset_faces(feature, body, names_of(body, found.first), distance, false);
  }
  const detail::DraftRounds taken = detail::run("offset faces", [&] {
    return detail::rounds_taken_away(body, chosen, found.first, found.second, detail::RoundsFor::Offset);
  });
  if (trace_on()) {
    for (const detail::DraftRounds::Round& round : taken.rounds) {
      trace("made again at radius " + std::to_string(round.radius) + " (layer " + std::to_string(round.layer) + "): " +
            (round.names.empty() ? std::string("?") : round.names.front()));
    }
  }
  const auto began = std::chrono::steady_clock::now();
  // The faces around the chain may run past the places of the roundings
  // taken away in the sharp body: those are made again on the result
  // (mitcad#5838's check is for the body a face move gives as it is).
  const ShapePtr moved = [&] {
    const detail::CarriedPastUnchecked unchecked;
    return offset_faces(feature, *taken.sharp, names_of(*taken.sharp, taken.chain), distance, false);
  }();
  trace("the chain offset in " +
        std::to_string(std::chrono::duration<double>(std::chrono::steady_clock::now() - began).count()) + " s");
  return detail::run("offset faces",
                     [&] { return detail::round_again(*moved, taken, detail::RoundsFor::Offset); });
}

// The cylinder a face lies on: its own surface, or the one a surface stored
// as another type lies on (analytic_surface, as face_cylinder reads it).
std::optional<gp_Cylinder> cylinder_under(const TopoDS_Face& face) {
  const occ::handle<Geom_Surface> analytic = analytic_surface(face);
  if (analytic.IsNull()) {
    return std::nullopt;
  }
  const GeomAdaptor_Surface surface(analytic);
  if (surface.GetType() != GeomAbs_Cylinder) {
    return std::nullopt;
  }
  return surface.Cylinder();
}

} // namespace

void detail::offset_carried_trace(const std::string& line) { trace(line); }

bool detail::offset_carried_traced() { return trace_on(); }

bool detail::one_cylinder(const gp_Cylinder& a, const gp_Cylinder& b) {
  constexpr double kSameLength = 1.0e-5; // mm
  return parallel(a.Axis().Direction(), b.Axis().Direction()) &&
         gp_Lin(a.Axis()).Distance(b.Axis().Location()) <= kSameLength &&
         std::abs(a.Radius() - b.Radius()) <= kSameLength;
}

ShapePtr offset_faces_carrying_tangent(const std::string& feature, const Shape& body,
                                       const std::vector<std::string>& faces, double distance) {
  detail::require_finite("offset distance", distance);
  if (distance == 0.0) {
    throw std::invalid_argument("the offset distance must not be zero");
  }
  const std::vector<int> chosen = detail::resolve_faces(body, faces, "faces to offset");
  const std::optional<gp_Dir> along = common_direction(body, chosen);
  if (!along) {
    // No direction to carry the chain along: the faces move alone.
    trace("the chosen faces share no direction they run along; they move alone");
    return offset_faces(feature, body, faces, distance, false);
  }
  const gp_Dir direction = *along;
  const auto found = detail::run("offset faces", [&] {
    return detail::chain_and_rounds_along(body, chosen,
                                          [&](const TopoDS_Face& face) { return runs_along(face, direction); });
  });
  if (trace_on()) {
    char text[120];
    std::snprintf(text, sizeof text, "along (%.6f, %.6f, %.6f): %zu chosen, %zu in the chain, %zu roundings beside it",
                  direction.X(), direction.Y(), direction.Z(), chosen.size(), found.first.size(),
                  found.second.size());
    trace(text);
    for (const int f : found.first) {
      trace("in the chain: " + detail::primary_name(body, f));
    }
    for (const int f : found.second) {
      trace("rounding beside it: " + detail::primary_name(body, f));
    }
  }
  return offset_found(feature, body, chosen, found, distance);
}

ShapePtr offset_faces_keeping_rounds(const std::string& feature, const Shape& body,
                                     const std::vector<std::string>& faces, double distance) {
  detail::require_finite("offset distance", distance);
  if (distance == 0.0) {
    throw std::invalid_argument("the offset distance must not be zero");
  }
  detail::require_surfaces(body.occt(), "offset faces");
  const std::vector<int> chosen = detail::resolve_faces(body, faces, "faces to offset");
  std::vector<gp_Cylinder> cylinders;
  for (const int f : chosen) {
    if (const std::optional<gp_Cylinder> cylinder = cylinder_under(body.face(f))) {
      cylinders.push_back(*cylinder);
    }
  }
  const auto found = detail::run("offset faces", [&] {
    return detail::chain_and_rounds_along(body, chosen, [&](const TopoDS_Face& face) {
      const std::optional<gp_Cylinder> own = cylinder_under(face);
      return own && std::any_of(cylinders.begin(), cylinders.end(),
                                [&](const gp_Cylinder& cylinder) { return detail::one_cylinder(cylinder, *own); });
    });
  });
  bool flat_beside = false;
  for (const int f : found.second) {
    const TopoDS_Face beside = body.face(f);
    for (const gp_Cylinder& cylinder : cylinders) {
      if (runs_along(beside, cylinder.Axis().Direction())) {
        throw std::invalid_argument(
            "the round face runs smoothly into the faces along its sides, as a rounding or the end of a slot does, "
            "so its radius cannot change about its axis without moving them: set the radius of a rounding with Fillet "
            "Radius or in its own feature, a slot in its sketch");
      }
    }
    flat_beside = flat_beside || BRepAdaptor_Surface(beside, false).GetType() == GeomAbs_Plane;
  }
  if (flat_beside) {
    // A piece of a flat face beside its other piece, in one plane: no
    // rounding to make again. It moves alone, as offset_faces moves it.
    return offset_faces(feature, body, names_of(body, found.first), distance, false);
  }
  return offset_found(feature, body, chosen, found, distance);
}

} // namespace mitcad::geometry
