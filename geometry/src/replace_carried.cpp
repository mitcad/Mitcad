// SPDX-License-Identifier: MIT
// Replace face whose tangent chain is carried along with the faces replaced
// (mitcad#4429; faceops.hpp, replace_faces_carrying_tangent).
#include <algorithm>
#include <cmath>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRep_Tool.hxx>
#include <Geom_Surface.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "face_select.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "replace.hpp"
#include "util.hpp"

namespace mitcad::geometry {

namespace {

// How far apart (mm) the faces replaced may lie from one plane, and the
// target from them, to count as in it: the kernel's own tolerance.
constexpr double kLevel = 1.0e-6;

// How near to 1 the cosine between a face's normal and the target's must be
// for the two to count as parallel.
constexpr double kParallelCosine = 1.0e-9;

// The target's plane: a plane, a flat face, or a body whose faces all lie in
// one plane (a flat surface body). Refused in words for any other target.
gp_Pln target_plane(const Tool& target) {
  if (target.kind == Tool::Kind::Plane || target.kind == Tool::Kind::Face) {
    return detail::tool_plane(target, "the target face");
  }
  if (target.kind == Tool::Kind::Body && target.shape && target.shape->face_count() > 0) {
    std::optional<gp_Pln> first;
    bool flat = true;
    for (int i = 0; i < target.shape->face_count() && flat; ++i) {
      const std::optional<gp_Pln> plane = detail::reference_plane(target.shape->face(i));
      if (!plane) {
        flat = false;
      } else if (!first) {
        first = plane;
      } else {
        const double cosine = std::abs(first->Axis().Direction().Dot(plane->Axis().Direction()));
        flat = 1.0 - cosine <= kParallelCosine && first->Distance(plane->Location()) <= kLevel;
      }
    }
    if (flat && first) {
      return *first;
    }
  }
  throw std::invalid_argument(
      "the faces tangent to the replaced faces can move with them only onto a plane or a flat face");
}

// A point of the face (its first vertex; a face without one, the middle of
// its surface's bounds).
gp_Pnt point_of(const TopoDS_Face& face) {
  TopExp_Explorer it(face, TopAbs_VERTEX);
  if (it.More()) {
    return BRep_Tool::Pnt(TopoDS::Vertex(it.Current()));
  }
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  surface->Bounds(u0, u1, v0, v1);
  return surface->Value(0.5 * (u0 + u1), 0.5 * (v0 + v1));
}

// The faces of `result` named as one of the faces replaced carry `name`
// instead of those names; every other name stays.
ShapePtr renamed(const Shape& body, const std::vector<int>& replaced, const ShapePtr& result,
                 const std::string& name) {
  std::set<std::string> old;
  for (const int f : replaced) {
    const NameList& names = body.face_names(f);
    old.insert(names.begin(), names.end());
  }
  std::vector<Shape::NamedFace> named;
  for (int i = 0; i < result->face_count(); ++i) {
    NameList names;
    bool was_replaced = false;
    for (const std::string& n : result->face_names(i)) {
      if (old.count(n) != 0) {
        was_replaced = true;
      } else {
        names.push_back(n);
      }
    }
    if (was_replaced) {
      names.insert(names.begin(), name);
    }
    named.push_back({result->face(i), names});
  }
  return std::make_shared<Shape>(result->occt(), named);
}

} // namespace

ShapePtr replace_faces_carrying_tangent(const std::string& feature, const Shape& body,
                                        const std::vector<std::string>& faces, const Tool& target) {
  if (target.kind == Tool::Kind::Curves) {
    throw std::invalid_argument("the target must be a plane, a face or a body");
  }
  detail::require_surfaces(body.occt(), "replace faces");
  if (target.shape) {
    detail::require_surfaces(target.shape->occt(), "the target");
  }
  const std::vector<int> chosen = detail::resolve_faces(body, faces, "faces to replace");
  const std::vector<int> chain = detail::tangent_closure(body, chosen);
  if (chain.size() == chosen.size()) {
    // No face is tangent to them: the replace face of the faces alone.
    return replace_faces(feature, body, faces, target, false);
  }
  const gp_Pln plane = target_plane(target);
  const gp_Dir up = plane.Axis().Direction();
  // One translation for all of them: the faces replaced flat, parallel to
  // the target and in one plane, moved along their normal onto it.
  std::optional<double> distance;
  gp_Dir normal = up;
  for (const int f : chosen) {
    const std::string face = detail::primary_name(body, f);
    const std::optional<gp_Pln> own = detail::face_plane(body.face(f));
    if (!own) {
      throw std::invalid_argument(face_error(
          face, "the faces tangent to the replaced faces can move with them only where the replaced faces are flat",
          "the faces tangent to the replaced faces can move with them only where the replaced faces are flat: face " +
              face + " is not"));
    }
    const gp_Dir n = own->Axis().Direction();
    if (1.0 - std::abs(n.Dot(up)) > kParallelCosine) {
      throw std::invalid_argument(face_error(
          face, "the faces tangent to the replaced faces can move with them only onto a target parallel to them",
          "the faces tangent to the replaced faces can move with them only onto a target parallel to them: face " +
              face + " is not parallel to the target"));
    }
    // (Along the first face's normal: each face's distance to the target.)
    if (!distance) {
      normal = n;
    }
    const double d = gp_Vec(point_of(body.face(f)), plane.Location()).Dot(gp_Vec(normal));
    if (!distance) {
      distance = d;
    } else if (std::abs(d - *distance) > kLevel) {
      throw std::invalid_argument(face_error(
          face, "the faces tangent to the replaced faces can move with them only where the replaced faces lie in one plane",
          "the faces tangent to the replaced faces can move with them only where the replaced faces lie in one plane: "
          "face " +
              face + " is not in the plane of the others"));
    }
  }
  const std::string name = face_name(feature, "replace", detail::primary_name(body, chosen.front()));
  if (std::abs(*distance) <= kLevel) {
    // Already on the target: only the names change.
    return renamed(body, chosen, std::make_shared<Shape>(body), name);
  }
  gp_Trsf motion;
  motion.SetTranslation(gp_Vec(normal) * *distance);
  return detail::run("replace faces", [&] {
    // The chain moves rigidly, the faces outside it follow (Move Face's
    // rebuild, mitcad#343, and its ways where the topology changes).
    const ShapePtr moved = detail::move_faces_rigidly(feature, body, chain, motion);
    ShapePtr result = renamed(body, chosen, moved, name);
    detail::require_valid(result->occt(), "replacing faces");
    if (!(std::abs(detail::volume_of(result->occt())) > kLevel)) {
      throw std::runtime_error("replacing faces produced an empty body");
    }
    return result;
  });
}

} // namespace mitcad::geometry
