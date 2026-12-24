// SPDX-License-Identifier: MIT
#include "mitcad/geometry/surface_type.hpp"

#include <cstddef>
#include <exception>

#include <BRepAdaptor_Surface.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <OSD_Parallel.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopLoc_Location.hxx>

#include "canonical.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// A surface is analytic within this: OCCT's confusion tolerance, as
// canonical.cpp's kExact (the roundings OCCT walks as B-splines lie within
// 1e-13 of their cylinders).
constexpr double kExact = 1e-7;

SurfaceType type_of(GeomAbs_SurfaceType type) {
  switch (type) {
  case GeomAbs_Plane:
    return SurfaceType::Plane;
  case GeomAbs_Cylinder:
    return SurfaceType::Cylinder;
  case GeomAbs_Cone:
    return SurfaceType::Cone;
  case GeomAbs_Sphere:
    return SurfaceType::Sphere;
  case GeomAbs_Torus:
    return SurfaceType::Torus;
  case GeomAbs_BezierSurface:
  case GeomAbs_BSplineSurface:
    return SurfaceType::Spline;
  case GeomAbs_SurfaceOfRevolution:
    return SurfaceType::Revolution;
  case GeomAbs_SurfaceOfExtrusion:
    return SurfaceType::Extrusion;
  case GeomAbs_OffsetSurface:
    return SurfaceType::Offset;
  default:
    return SurfaceType::Other;
  }
}

} // namespace

FaceSurfaceType face_surface_type(const TopoDS_Face& face) {
  FaceSurfaceType out;
  if (face.IsNull()) {
    return out;
  }
  TopLoc_Location location;
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  if (surface.IsNull()) {
    return out; // a mesh body's triangles
  }
  try {
    OCC_CATCH_SIGNALS
    // (The surface's type needs no parameter bounds of the face.)
    out.stored = type_of(BRepAdaptor_Surface(face, false).GetType());
    out.analytic = out.stored;
    if (out.stored != SurfaceType::Spline) {
      return out;
    }
    if (surface->IsKind(STANDARD_TYPE(Geom_RectangularTrimmedSurface))) {
      surface = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)->BasisSurface();
    }
    const occ::handle<Geom_Surface> analytic = detail::spline_analytic(surface, kExact);
    if (!analytic.IsNull()) {
      const SurfaceType found = type_of(GeomAdaptor_Surface(analytic).GetType());
      // Only the five analytic surfaces (spline_analytic gives no other).
      if (found == SurfaceType::Plane || found == SurfaceType::Cylinder || found == SurfaceType::Cone ||
          found == SurfaceType::Sphere || found == SurfaceType::Torus) {
        out.analytic = found;
      }
    }
  } catch (const Standard_Failure&) {
    // The recognition failed: the face keeps its stored type.
  }
  return out;
}

std::vector<FaceSurfaceType> face_surface_types(const Shape& shape) {
  return detail::run("surface types of faces", [&] {
    // (The faces read here: the input check's bookkeeping is the calling
    // thread's.)
    std::vector<TopoDS_Face> each;
    each.reserve(static_cast<std::size_t>(shape.face_count()));
    for (int i = 0; i < shape.face_count(); ++i) {
      each.push_back(shape.face(i));
    }
    std::vector<FaceSurfaceType> types(each.size());
    // The recognition of a large spline takes a while: on all cores.
    OSD_Parallel::For(
        0, static_cast<int>(each.size()),
        [&](int i) {
          const auto k = static_cast<std::size_t>(i);
          try {
            types[k] = face_surface_type(each[k]);
          } catch (const std::exception&) {
            types[k] = FaceSurfaceType{SurfaceType::Other, SurfaceType::Other};
          }
        },
        each.size() < 8);
    return types;
  });
}

const char* surface_type_name(SurfaceType type) {
  switch (type) {
  case SurfaceType::Plane:
    return "plane";
  case SurfaceType::Cylinder:
    return "cylinder";
  case SurfaceType::Cone:
    return "cone";
  case SurfaceType::Sphere:
    return "sphere";
  case SurfaceType::Torus:
    return "torus";
  case SurfaceType::Spline:
    return "spline";
  case SurfaceType::Revolution:
    return "revolution";
  case SurfaceType::Extrusion:
    return "extrusion";
  case SurfaceType::Offset:
    return "offset";
  case SurfaceType::Other:
    return "other";
  case SurfaceType::None:
    break;
  }
  return "mesh";
}

} // namespace mitcad::geometry
