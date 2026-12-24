// SPDX-License-Identifier: MIT
#pragma once

// The types of faces' surfaces (mitcad#5960): what Measure's titles call a
// face ("cylindrical face", "spline face", "cylindrical face (spline)") and
// the classes Surface Type Analysis colors faces by.
//
// A face's stored type is its surface's as OCCT reads it
// (BRepAdaptor_Surface::GetType): a plane, cylinder, cone, sphere or torus,
// a B-spline or Bezier surface (both "spline"), a surface of revolution or
// of linear extrusion, an offset surface, or another one. A spline face
// that lies within 1e-7 mm of a plane, cylinder, cone, sphere or torus all
// over (OCCT's confusion tolerance, as GeomConvert_SurfToAnaSurf finds it:
// the recognition canonical.cpp's analytic_face gives the faces of
// dressups, src/canonical.hpp spline_analytic) has that surface as its
// analytic type; every other face's analytic type is its stored one.

#include <vector>

#include <TopoDS_Face.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

enum class SurfaceType {
  Plane,
  Cylinder,
  Cone,
  Sphere,
  Torus,
  // A B-spline or Bezier surface.
  Spline,
  Revolution,
  Extrusion,
  Offset,
  Other,
  // No surface: a mesh body's triangles.
  None,
};

struct FaceSurfaceType {
  // The face's own surface's type.
  SurfaceType stored = SurfaceType::None;
  // For a Spline face within 1e-7 mm of a plane, cylinder, cone, sphere or
  // torus: that surface's type; else `stored`.
  SurfaceType analytic = SurfaceType::None;
  // A spline face recognised as an analytic surface.
  bool onAnalytic() const { return stored == SurfaceType::Spline && analytic != SurfaceType::Spline; }
};

// The face's types (in its place: the location does not change them). A
// surface OCCT cannot read keeps what was read of it.
FaceSurfaceType face_surface_type(const TopoDS_Face& face);

// face_surface_type of every face of the shape, in its face order
// (Shape::face), the faces on OCCT's threads.
std::vector<FaceSurfaceType> face_surface_types(const Shape& shape);

// "plane", "cylinder", "cone", "sphere", "torus", "spline", "revolution",
// "extrusion", "offset", "other" or "mesh" (None): the kernel's words
// (Kernel::face_surface_types).
const char* surface_type_name(SurfaceType type);

} // namespace mitcad::geometry
