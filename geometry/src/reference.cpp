// SPDX-License-Identifier: MIT
#include "mitcad/geometry/reference.hpp"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <limits>
#include <optional>
#include <stdexcept>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_Surface.hxx>
#include <Precision.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>

#include "face_select.hpp"
#include "mitcad/geometry/datum.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

std::vector<TopoDS_Face> faces_named(const Shape& shape, const std::string& face) {
  std::vector<TopoDS_Face> faces;
  for (const int i : shape.find_faces(face)) {
    faces.push_back(shape.face(i));
  }
  if (faces.empty()) {
    throw std::invalid_argument(no_face_error(face));
  }
  return faces;
}

// The cylinder or cone a face lies on: its own surface, or the one a
// surface stored as another type lies within 1e-6 mm of (mitcad#1855, as
// face_geometry reads it).
std::optional<gp_Cylinder> cylinder_of(const TopoDS_Face& face) {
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

std::optional<gp_Cone> cone_of(const TopoDS_Face& face) {
  const occ::handle<Geom_Surface> analytic = analytic_surface(face);
  if (analytic.IsNull()) {
    return std::nullopt;
  }
  const GeomAdaptor_Surface surface(analytic);
  if (surface.GetType() != GeomAbs_Cone) {
    return std::nullopt;
  }
  return surface.Cone();
}

// The face's normal at the middle of its parameter range, out of the material.
gp_Dir outward_normal(const TopoDS_Face& face, gp_Pnt& point) {
  const BRepAdaptor_Surface surface(face);
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  gp_Vec du;
  gp_Vec dv;
  surface.D1((u0 + u1) / 2.0, (v0 + v1) / 2.0, point, du, dv);
  gp_Dir normal(du.Crossed(dv));
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  return normal;
}

// Takes the ends of a face along the axis into `low` and `high`: its
// vertices, and points of its edges.
void extend_along(const TopoDS_Face& face, const gp_Ax1& axis, double& low, double& high) {
  constexpr int kSamples = 32;
  const auto take = [&](const gp_Pnt& point) {
    const double t = gp_Vec(axis.Location(), point).Dot(gp_Vec(axis.Direction()));
    low = std::min(low, t);
    high = std::max(high, t);
  };
  for (TopExp_Explorer it(face, TopAbs_VERTEX); it.More(); it.Next()) {
    take(BRep_Tool::Pnt(TopoDS::Vertex(it.Current())));
  }
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    for (int k = 0; k <= kSamples; ++k) {
      take(curve.Value(first + (last - first) * k / kSamples));
    }
  }
}

} // namespace

gp_Pln face_plane(const Shape& shape, const std::string& face) {
  return detail::run("face plane", [&] {
    const std::vector<TopoDS_Face> faces = faces_named(shape, face);
    // A plane, or a flat spline face (a sheet body's wall, mitcad#1554).
    const std::optional<gp_Pln> found = detail::reference_plane(faces.front());
    if (!found) {
      throw std::invalid_argument(face_error(face, "the face is not planar", "face " + face + " is not planar"));
    }
    const gp_Dir normal = found->Axis().Direction();
    GProp_GProps props;
    for (const TopoDS_Face& piece : faces) {
      GProp_GProps own;
      BRepGProp::SurfaceProperties(piece, own);
      props.Add(own);
    }
    // The centre of mass of the pieces, put on the plane.
    const gp_Pln& plane = *found;
    const gp_Pnt centre = props.CentreOfMass();
    const double height = gp_Vec(plane.Location(), centre).Dot(gp_Vec(plane.Axis().Direction()));
    return gp_Pln(centre.Translated(gp_Vec(plane.Axis().Direction()) * -height), normal);
  });
}

CylinderFace face_cylinder(const Shape& shape, const std::string& face) {
  return detail::run("face cylinder", [&] {
    const std::vector<TopoDS_Face> faces = faces_named(shape, face);
    const std::optional<gp_Cylinder> first = cylinder_of(faces.front());
    if (!first) {
      throw std::invalid_argument(face_error(face, "the face is not cylindrical", "face " + face + " is not cylindrical"));
    }
    const gp_Cylinder cylinder = *first;
    const gp_Ax1 axis = cylinder.Axis();
    double low = std::numeric_limits<double>::infinity();
    double high = -std::numeric_limits<double>::infinity();
    for (const TopoDS_Face& piece : faces) {
      const std::optional<gp_Cylinder> own = cylinder_of(piece);
      if (!own || !own->Axis().IsCoaxial(axis, 1.0e-9, Precision::Confusion()) ||
          std::abs(own->Radius() - cylinder.Radius()) > Precision::Confusion()) {
        throw std::invalid_argument(
            face_error(face, "the pieces of the face are not one cylinder", "the pieces of face " + face + " are not one cylinder"));
      }
      double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
      BRepTools::UVBounds(piece, u0, u1, v0, v1);
      // Points of the face's parameter range, measured along the axis: on a
      // cylinder's own surface its ends are at v0 and v1; a spline's
      // (mitcad#1855) may run along the axis in either parameter.
      const BRepAdaptor_Surface stored(piece);
      for (const double u : {u0, 0.5 * (u0 + u1), u1}) {
        for (const double v : {v0, 0.5 * (v0 + v1), v1}) {
          const gp_Pnt p = stored.Value(u, v);
          const double t = gp_Vec(axis.Location(), p).Dot(gp_Vec(axis.Direction()));
          low = std::min(low, t);
          high = std::max(high, t);
        }
      }
    }
    CylinderFace result;
    result.axis = gp_Ax1(axis.Location().Translated(gp_Vec(axis.Direction()) * low), axis.Direction());
    result.radius = cylinder.Radius();
    result.length = high - low;
    gp_Pnt point;
    const gp_Dir normal = outward_normal(faces.front(), point);
    const gp_Vec radial(gp_Pnt(axis.Location().XYZ() +
                               axis.Direction().XYZ() *
                                   gp_Vec(axis.Location(), point).Dot(gp_Vec(axis.Direction()))),
                        point);
    result.internal = radial.Dot(gp_Vec(normal)) < 0.0;
    return result;
  });
}

ConeFace face_cone(const Shape& shape, const std::string& face) {
  return detail::run("face cone", [&] {
    const std::vector<TopoDS_Face> faces = faces_named(shape, face);
    const std::optional<gp_Cone> first = cone_of(faces.front());
    if (!first) {
      throw std::invalid_argument(face_error(face, "the face is not conical", "face " + face + " is not conical"));
    }
    const gp_Cone cone = *first;
    for (const TopoDS_Face& piece : faces) {
      const std::optional<gp_Cone> own = cone_of(piece);
      if (!own || own->Apex().Distance(cone.Apex()) > Precision::Confusion() ||
          !own->Axis().IsParallel(cone.Axis(), 1.0e-9)) {
        throw std::invalid_argument(
            face_error(face, "the pieces of the face are not one cone", "the pieces of face " + face + " are not one cone"));
      }
    }
    ConeFace result;
    result.apex = cone.Apex();
    // OCCT's semi-angle is negative when the radius shrinks along the axis.
    result.axis = cone.SemiAngle() < 0.0 ? cone.Axis().Direction().Reversed() : cone.Axis().Direction();
    result.half_angle = std::abs(cone.SemiAngle());
    gp_Pnt point;
    const gp_Dir normal = outward_normal(faces.front(), point);
    const gp_Vec along(result.axis);
    const gp_Vec from(result.apex, point);
    const gp_Vec radial = from - along * from.Dot(along);
    result.internal = radial.Dot(gp_Vec(normal)) < 0.0;
    return result;
  });
}

std::vector<EndCone> end_cones(const Shape& shape, const CylinderFace& cylinder) {
  // How far a cone's axis may lie from the cylinder's, mm and radians: what
  // the features' own arithmetic leaves.
  constexpr double kSameLine = 1.0e-5;
  constexpr double kSameDirection = 1.0e-6;
  return detail::run("cones at a cylinder's ends", [&] {
    const gp_Lin line(cylinder.axis);
    const gp_Vec along(cylinder.axis.Direction());
    std::vector<EndCone> found;
    for (int i = 0; i < shape.face_count(); ++i) {
      const TopoDS_Face face = shape.face(i);
      // (Its kind is kept: a thread's many spline flanks are read once.)
      const char* const kind = analytic_kind(face);
      if (kind == nullptr || std::strcmp(kind, "cone") != 0) {
        continue;
      }
      const std::optional<gp_Cone> cone = cone_of(face);
      if (!cone || !cone->Axis().Direction().IsParallel(cylinder.axis.Direction(), kSameDirection) ||
          line.Distance(cone->Apex()) > kSameLine) {
        continue;
      }
      gp_Pnt point;
      const gp_Dir normal = outward_normal(face, point);
      const double height = gp_Vec(line.Location(), point).Dot(along);
      const gp_Vec radial(line.Location().Translated(along * height), point);
      if ((radial.Dot(gp_Vec(normal)) < 0.0) != cylinder.internal) {
        continue;
      }
      // Where the radius grows along the cylinder's axis, and by how much.
      // (OCCT's semi-angle is negative when it shrinks along the cone's.)
      const bool same_way = cone->Axis().Direction().Dot(cylinder.axis.Direction()) > 0.0;
      const double grows = (cone->SemiAngle() > 0.0) == same_way ? 1.0 : -1.0;
      const double slope = std::tan(std::abs(cone->SemiAngle()));
      EndCone own;
      own.slope = slope;
      own.junction = gp_Vec(line.Location(), cone->Apex()).Dot(along) + grows * cylinder.radius / slope;
      double low = std::numeric_limits<double>::infinity();
      double high = -std::numeric_limits<double>::infinity();
      extend_along(face, cylinder.axis, low, high);
      // Away from the cylinder a bore widens and a shaft narrows.
      const bool upwards = (grows > 0.0) == cylinder.internal;
      own.near_end = upwards ? low : high;
      own.far_end = upwards ? high : low;
      if (upwards ? own.far_end <= own.junction : own.far_end >= own.junction) {
        continue;
      }
      const auto same = std::find_if(found.begin(), found.end(), [&](const EndCone& other) {
        return std::abs(other.junction - own.junction) <= kSameLine &&
               std::abs(other.slope - own.slope) <= kSameDirection &&
               (other.far_end > other.junction) == upwards;
      });
      if (same == found.end()) {
        found.push_back(own);
      } else if (upwards) {
        same->near_end = std::min(same->near_end, own.near_end);
        same->far_end = std::max(same->far_end, own.far_end);
      } else {
        same->near_end = std::max(same->near_end, own.near_end);
        same->far_end = std::min(same->far_end, own.far_end);
      }
    }
    return found;
  });
}

std::optional<std::pair<double, double>> faces_along(const Shape& shape, const std::vector<std::string>& faces,
                                                     const gp_Ax1& axis) {
  return detail::run("faces along an axis", [&]() -> std::optional<std::pair<double, double>> {
    double low = std::numeric_limits<double>::infinity();
    double high = -std::numeric_limits<double>::infinity();
    for (const std::string& face : faces) {
      for (const int i : shape.matching_faces(face)) {
        extend_along(shape.face(i), axis, low, high);
      }
    }
    if (low > high) {
      return std::nullopt;
    }
    return std::make_pair(low, high);
  });
}

} // namespace mitcad::geometry
