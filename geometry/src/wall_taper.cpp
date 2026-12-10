// SPDX-License-Identifier: MIT
// Walls of an extrusion leaned one by one (Taper Edges, mitcad#3910): the
// walls of the profile edges picked lean, each by its own angle, the others
// stay straight. Each leaned wall is drafted about its line on the
// neutral plane, as `tapered` drafts all of them; the straight walls beside
// it are met where its leaned plane crosses them.
#include <cstddef>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopoDS_Shape.hxx>

#include "history.hpp"
#include "mitcad/geometry/naming.hpp"
#include "sweep.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

// The messages are listed in core/model-base (KernelError::TAPER_EDGES_*)
// for the translations.
const char* const kNotDraftable =
    "a selected taper edge is an ellipse or a spline, whose wall only the taper of all edges leans; select lines, "
    "arcs and circles, or set Taper Edges to All Edges";
const char* const kNotLeaned =
    "the walls of the selected taper edges could not be leaned by their angles; make the angles smaller";
const char* const kCrossing =
    "the leaned walls of the selected taper edges cross the walls beside them before the end of the extrusion; "
    "make the angles or the distance smaller";

bool is_cap(const NameList& names, const NameList& caps) {
  for (const std::string& cap : caps) {
    for (const std::string& name : names) {
      if (name == cap) {
        return true;
      }
    }
  }
  return false;
}

} // namespace

ShapePtr tapered_walls(const Shape& solid, const gp_Pln& neutral, const gp_Dir& pull, const WallTapers& walls,
                       const NameList& caps) {
  const int count = solid.face_count();
  // Each face's angle: a cap none, a wall its pick's or 0.
  std::vector<std::optional<double>> angles(static_cast<std::size_t>(count));
  for (int i = 0; i < count; ++i) {
    const NameList& names = solid.face_names(i);
    if (is_cap(names, caps)) {
      continue;
    }
    double angle = 0.0;
    for (const WallTaper& wall : walls) {
      if (face_matches(names, wall.face)) {
        angle = wall.taper;
        break;
      }
    }
    angles[static_cast<std::size_t>(i)] = angle;
  }
  // Whether any wall leans, and whether every wall leans by one angle.
  std::optional<double> common;
  bool alike = true;
  bool any = false;
  for (const std::optional<double>& angle : angles) {
    if (!angle) {
      continue;
    }
    any = any || *angle != 0.0;
    if (!common) {
      common = *angle;
    } else if (*common != *angle) {
      alike = false;
    }
  }
  if (!any) {
    // (A profile face none of whose edges was picked.)
    return std::make_shared<Shape>(solid);
  }
  if (alike && common) {
    // Every wall by one angle: the taper of all edges, its result.
    return tapered(solid, neutral, pull, *common, caps);
  }
  BRepOffsetAPI_DraftAngle draft(solid.occt());
  for (int i = 0; i < count; ++i) {
    const std::optional<double>& angle = angles[static_cast<std::size_t>(i)];
    if (!angle || *angle == 0.0) {
      continue;
    }
    // The draft leans planes, cylinders and cones (the walls of lines, arcs
    // and circles); the ruled taper of other curves leans all walls alike.
    const GeomAbs_SurfaceType kind = BRepAdaptor_Surface(solid.face(i), false).GetType();
    if (kind != GeomAbs_Plane && kind != GeomAbs_Cylinder && kind != GeomAbs_Cone) {
      throw std::invalid_argument(kNotDraftable);
    }
    // OCCT leans a face into the material for a positive angle.
    draft.Add(solid.face(i), pull, -*angle, neutral);
    if (!draft.AddDone()) {
      throw std::runtime_error(kNotLeaned);
    }
  }
  build(draft);
  if (!draft.IsDone() || draft.Shape().IsNull()) {
    throw std::runtime_error(kNotLeaned);
  }
  if (!is_valid(draft.Shape())) {
    throw std::runtime_error(kCrossing);
  }
  // The draft's Modified() does not list the leaned faces; ModifiedShape does.
  FaceNamer namer(draft.Shape());
  for (int i = 0; i < count; ++i) {
    const TopoDS_Shape image = draft.ModifiedShape(solid.face(i));
    for (const std::string& name : solid.face_names(i)) {
      namer.add(image, name);
    }
  }
  return namer.shape();
}

} // namespace mitcad::geometry::detail
