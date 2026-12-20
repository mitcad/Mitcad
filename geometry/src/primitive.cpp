// SPDX-License-Identifier: MIT
#include "mitcad/geometry/primitive.hpp"

#include <stdexcept>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// The role of a face by its outward normal in the frame: bottom and top
// along the normal, the box's sides counter-clockwise from -y. A curved
// face is side0, except a tube's bore (mitcad#5761): the cylinder of a
// radius below `bore_below` is side1.
std::string role(const TopoDS_Face& face, const Frame& frame, double bore_below) {
  const BRepAdaptor_Surface surface(face);
  if (surface.GetType() != GeomAbs_Plane) {
    if (surface.GetType() == GeomAbs_Cylinder && surface.Cylinder().Radius() < bore_below) {
      return "side1";
    }
    return "side0";
  }
  const gp_Dir normal = detail::planar_normal(face, surface.Plane());
  const double z = normal.Dot(frame.normal());
  const double x = normal.Dot(frame.x_axis);
  const double y = normal.Dot(frame.y_axis);
  if (z < -0.5) {
    return "bottom";
  }
  if (z > 0.5) {
    return "top";
  }
  if (y < -0.5) {
    return "side0";
  }
  if (x > 0.5) {
    return "side1";
  }
  if (y > 0.5) {
    return "side2";
  }
  return "side3";
}

} // namespace

ShapePtr primitive(const PrimitiveSpec& spec) {
  if (spec.kind == PrimitiveKind::Cone) {
    // A radius may be zero, the apex there (mitcad#2239).
    detail::require_finite("the radius", spec.a);
    detail::require_finite("the top radius", spec.b);
    if (spec.a < 0.0 || spec.b < 0.0) {
      throw std::invalid_argument("a cone's radius must not be negative");
    }
    if (spec.a <= 0.0 && spec.b <= 0.0) {
      throw std::invalid_argument("a cone needs a radius greater than zero at its base or its top");
    }
    if (spec.a == spec.b) {
      throw std::invalid_argument("a cone of equal radii is a cylinder");
    }
  } else {
    detail::require_positive("the size", spec.a);
  }
  if (spec.kind == PrimitiveKind::Box || spec.kind == PrimitiveKind::Torus || spec.kind == PrimitiveKind::Tube) {
    detail::require_positive("the size", spec.b);
  }
  if (spec.kind == PrimitiveKind::Box || spec.kind == PrimitiveKind::Cylinder || spec.kind == PrimitiveKind::Cone ||
      spec.kind == PrimitiveKind::Tube) {
    detail::require_positive("the height", spec.c);
  }
  if (spec.kind == PrimitiveKind::Torus && !(spec.b < spec.a)) {
    throw std::invalid_argument("the torus section is too large for its ring");
  }
  if (spec.kind == PrimitiveKind::Tube && !(spec.b < spec.a)) {
    throw std::invalid_argument("a tube's inner radius must be below its outer radius");
  }
  // Only a tube has a bore: its cylinders lie between the two radii.
  const double bore_below = spec.kind == PrimitiveKind::Tube ? (spec.a + spec.b) / 2.0 : 0.0;
  return detail::run("primitive", [&] {
    const gp_Ax2 axes(spec.frame.origin, spec.frame.normal(), spec.frame.x_axis);
    TopoDS_Shape solid;
    switch (spec.kind) {
    case PrimitiveKind::Box:
      solid = BRepPrimAPI_MakeBox(axes, spec.a, spec.b, spec.c).Shape();
      break;
    case PrimitiveKind::Cylinder:
      solid = BRepPrimAPI_MakeCylinder(axes, spec.a, spec.c).Shape();
      break;
    case PrimitiveKind::Sphere:
      solid = BRepPrimAPI_MakeSphere(axes, spec.a).Shape();
      break;
    case PrimitiveKind::Torus:
      solid = BRepPrimAPI_MakeTorus(axes, spec.a, spec.b).Shape();
      break;
    case PrimitiveKind::Cone:
      // The base disc (none for an apex) is `bottom`, the top disc `top`
      // and the conical face `side0`, by role() as a cylinder's.
      solid = BRepPrimAPI_MakeCone(axes, spec.a, spec.b, spec.c).Shape();
      break;
    case PrimitiveKind::Tube: {
      // The cylinder less a coaxial cylinder of the inner radius
      // (mitcad#5761). The bore's cylinder reaches a height past both
      // ends, so that no face of it lies on the tube's end discs: the ends
      // are the outer cylinder's discs, holed.
      const TopoDS_Shape outer = BRepPrimAPI_MakeCylinder(axes, spec.a, spec.c).Shape();
      const gp_Ax2 below = axes.Translated(gp_Vec(spec.frame.normal()) * -spec.c);
      const TopoDS_Shape bore = BRepPrimAPI_MakeCylinder(below, spec.b, 3.0 * spec.c).Shape();
      BRepAlgoAPI_Cut cut;
      NCollection_List<TopoDS_Shape> arguments;
      arguments.Append(outer);
      NCollection_List<TopoDS_Shape> tools;
      tools.Append(bore);
      cut.SetArguments(arguments);
      cut.SetTools(tools);
      detail::build(cut);
      if (!cut.IsDone() || cut.HasErrors()) {
        throw std::runtime_error("the tube's bore could not be cut from its cylinder");
      }
      TopExp_Explorer solids(cut.Shape(), TopAbs_SOLID);
      if (!solids.More()) {
        throw std::runtime_error("cutting the tube's bore left no solid");
      }
      solid = solids.Current();
      solids.Next();
      if (solids.More()) {
        throw std::runtime_error("cutting the tube's bore left more than one solid");
      }
      break;
    }
    }
    detail::FaceNamer namer(solid);
    for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face& face = TopoDS::Face(it.Current());
      namer.add(face, face_name(spec.feature, role(face, spec.frame, bore_below)));
    }
    namer.finish();
    detail::require_valid(namer.result(), "the primitive");
    return namer.shape();
  });
}

} // namespace mitcad::geometry
