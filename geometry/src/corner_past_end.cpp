// SPDX-License-Identifier: MIT
#include "corner_past_end.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <utility>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopAbs_State.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pln.hxx>
#include <gp_XYZ.hxx>

namespace mitcad::geometry::detail {

namespace {

// The least and the largest distance along `along` from `origin` of the
// corners of `box` (all of the box's points lie between them).
std::pair<double, double> box_along(const Bnd_Box& box, const gp_Pnt& origin, const gp_Dir& along) {
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  double low = 0.0;
  double high = 0.0;
  bool first = true;
  for (const double x : {x0, x1}) {
    for (const double y : {y0, y1}) {
      for (const double z : {z0, z1}) {
        const double t = (gp_XYZ(x, y, z) - origin.XYZ()).Dot(along.XYZ());
        low = first ? t : std::min(low, t);
        high = first ? t : std::max(high, t);
        first = false;
      }
    }
  }
  return {low, high};
}

// Whether the flat `face` lies on the plane through `origin` with the
// normal `normal`, within `near`.
bool on_plane(const TopoDS_Face& face, const gp_Pnt& origin, const gp_Dir& normal, double near) {
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Plane) {
    return false;
  }
  const gp_Pln plane = surface.Plane();
  return std::abs(std::abs(plane.Axis().Direction().Dot(normal)) - 1.0) <= 1.0e-9 &&
         std::abs(gp_Vec(origin, plane.Location()).Dot(gp_Vec(normal))) <= near;
}

// The kind of `surface` in words.
const char* kind_of(const BRepAdaptor_Surface& surface) {
  switch (surface.GetType()) {
  case GeomAbs_Plane:
    return "flat";
  case GeomAbs_Cylinder:
    return "cylindrical";
  case GeomAbs_Cone:
    return "conical";
  case GeomAbs_Sphere:
    return "spherical";
  case GeomAbs_Torus:
    return "toroidal";
  case GeomAbs_BezierSurface:
  case GeomAbs_BSplineSurface:
    return "free-form";
  case GeomAbs_SurfaceOfRevolution:
    return "revolved";
  case GeomAbs_SurfaceOfExtrusion:
    return "swept";
  case GeomAbs_OffsetSurface:
    return "offset";
  default:
    return "other";
  }
}

// Why `face` (its box `box`) leaves the corner past the end open, for the
// trace (corner_past_end_filled's `why`, mitcad#5641): its kind, how far
// past the end's plane its box reaches and, for a flat face, its normal's
// angle to the edge's line (0 for a face at right angles to the edge, as a
// pocket's floor) and its plane's distance from the end.
std::string reaching_in(const TopoDS_Face& face, const Bnd_Box& box, const gp_Pnt& apex, const gp_Dir& along,
                        double depth) {
  const BRepAdaptor_Surface surface(face, false);
  char text[320];
  if (box.IsOpen()) {
    std::snprintf(text, sizeof text,
                  "a %s face without bounds reaches into the corner past the end (looked at %.6g deep)",
                  kind_of(surface), depth);
    return text;
  }
  const std::pair<double, double> lies = box_along(box, apex, along);
  int written = std::snprintf(text, sizeof text,
                              "a %s face reaches into the corner past the end (looked at %.6g deep): its box "
                              "from %.6g to %.6g past the end's plane",
                              kind_of(surface), depth, lies.first, lies.second);
  if (surface.GetType() == GeomAbs_Plane && written > 0 && written < static_cast<int>(sizeof text)) {
    const gp_Pln plane = surface.Plane();
    const double cosine = std::min(1.0, std::abs(plane.Axis().Direction().Dot(along)));
    std::snprintf(text + written, sizeof text - static_cast<std::size_t>(written),
                  ", its normal at %.6g degrees to the edge's line, its plane %.6g from the end",
                  std::acos(cosine) * 180.0 / std::acos(-1.0), plane.Distance(apex));
  }
  return text;
}

} // namespace

bool corner_past_end_filled(const TopoDS_Shape& solid, BRepClass3d_SolidClassifier& classifier, const gp_Pnt& apex,
                            const gp_Vec& first, const gp_Vec& second, const gp_Dir& along, double depth,
                            double near, std::string* why) {
  const auto open = [why](const std::string& words) {
    if (why != nullptr) {
      *why = words;
    }
    return false;
  };
  try {
    OCC_CATCH_SIGNALS
    if (solid.IsNull() || !(depth > near) || !(near > 0.0)) {
      return open("no body, or the corner looked at no deeper than the distance allowed");
    }
    // (The edge's two planes: through `apex`, along `along` and each leg.)
    const gp_Vec normal0 = gp_Vec(along).Crossed(first);
    const gp_Vec normal1 = gp_Vec(along).Crossed(second);
    if (normal0.Magnitude() <= 1.0e-9 || normal1.Magnitude() <= 1.0e-9 ||
        normal0.Crossed(normal1).Magnitude() <= 1.0e-9 * normal0.Magnitude() * normal1.Magnitude()) {
      return open("the corner's legs do not span a corner at right angles to the edge");
    }
    const gp_Dir own0(normal0);
    const gp_Dir own1(normal1);
    Bnd_Box prism;
    for (const gp_Pnt& corner : {apex, apex.Translated(first), apex.Translated(second)}) {
      prism.Add(corner);
      prism.Add(corner.Translated(gp_Vec(along) * depth));
    }
    prism.Enlarge(near);
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
    TopExp::MapShapes(solid, TopAbs_FACE, faces);
    for (int f = 1; f <= faces.Extent(); ++f) {
      const TopoDS_Face& face = TopoDS::Face(faces(f));
      Bnd_Box box;
      // (Not from a triangulation, whose box may fall short of the face.)
      BRepBndLib::Add(face, box, false);
      if (box.IsVoid()) {
        return open("a face of the body has no box");
      }
      if (box.IsOut(prism)) {
        continue;
      }
      if (!box.IsOpen()) {
        const std::pair<double, double> lies = box_along(box, apex, along);
        if (lies.second <= near || lies.first >= depth + near) {
          continue;
        }
      }
      if (on_plane(face, apex, along, near) || on_plane(face, apex, own0, near) || on_plane(face, apex, own1, near)) {
        continue;
      }
      return why == nullptr ? false : open(reaching_in(face, box, apex, along, depth));
    }
    // (No face reaches into the prism: inside, it is all material or all
    // air; its middle tells which.)
    const gp_Pnt middle = apex.Translated((first + second) / 3.0 + gp_Vec(along) * (0.5 * depth));
    classifier.Perform(middle, 0.1 * near);
    const TopAbs_State state = classifier.State();
    if (state == TopAbs_IN) {
      return true;
    }
    return open(state == TopAbs_OUT  ? "no face reaches into the corner past the end, and it is air"
                : state == TopAbs_ON ? "no face reaches into the corner past the end, and its middle is on a face"
                                     : "no face reaches into the corner past the end, and its middle is not told");
  } catch (const Standard_Failure&) {
    return open("the geometry kernel failed while the corner past the end was looked at");
  }
}

} // namespace mitcad::geometry::detail
