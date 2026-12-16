// SPDX-License-Identifier: MIT
// Wrap Body (mitcad#5024; wrap_body.hpp): a body bent round an axis
// parallel to a neutral plane, carried face for face through the map of
// space (space_map.hpp, as a wrapped Emboss's taper is), with the faces and
// edges whose images are planes, cylinders and lines laid on them exactly.
#include "mitcad/geometry/wrap_body.hpp"

#include <algorithm>
#include <cmath>
#include <optional>
#include <stdexcept>
#include <string>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ElSLib.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Curve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Ellipse.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "space_map.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kWrapPi = 3.14159265358979323846;
// Directions within this angle (radians) are taken as parallel or at right
// angles: the axis to the plane, a face's normal to the wrap's directions.
constexpr double kAngular = 1.0e-9;
// The relative tolerance of the full turn and of the axis' reach.
constexpr double kRelative = 1.0e-9;

gp_Pnt point_of(const std::array<double, 3>& p) { return gp_Pnt(p[0], p[1], p[2]); }

gp_Vec vector_of(const std::array<double, 3>& v) { return gp_Vec(v[0], v[1], v[2]); }

// The wrap's frame: s along `across`, t along `along`, h along `away` from
// `origin`; the axis runs through `centre` along `along`.
struct Frame {
  gp_Pnt origin;
  gp_Dir along;
  gp_Dir away;
  gp_Dir across;
  double radius = 0.0;
  gp_Pnt centre;

  // A point's (s, t, h).
  void local(const gp_Pnt& p, double& s, double& t, double& h) const {
    const gp_Vec d(origin, p);
    s = d.Dot(gp_Vec(across));
    t = d.Dot(gp_Vec(along));
    h = d.Dot(gp_Vec(away));
  }

  // The map.
  gp_Pnt wrapped(const gp_Pnt& p) const {
    double s = 0.0;
    double t = 0.0;
    double h = 0.0;
    local(p, s, t, h);
    const double phi = s / radius;
    const double r = radius + h;
    return centre.Translated(gp_Vec(along) * t + gp_Vec(away) * (r * std::cos(phi)) +
                             gp_Vec(across) * (r * std::sin(phi)));
  }

  // The rigid motion the map makes of the points at `s`: across by -s, then
  // turned by s / R about the axis.
  gp_Trsf rigid_at(double s) const {
    gp_Trsf shift;
    shift.SetTranslation(gp_Vec(across) * -s);
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(centre, along), s / radius);
    return turn * shift;
  }

  // The frame whose x, y and z are s, t and h: the map from model
  // coordinates into it.
  gp_Trsf to_local() const {
    gp_Trsf trsf;
    trsf.SetTransformation(gp_Ax3(origin, away, across));
    return trsf;
  }
};

Frame frame_of(const WrapBodySpec& spec) {
  for (double v : spec.origin) {
    detail::require_finite("the wrap's axis", v);
  }
  for (double v : spec.along) {
    detail::require_finite("the wrap's axis", v);
  }
  for (double v : spec.away) {
    detail::require_finite("the wrap's neutral face", v);
  }
  if (!std::isfinite(spec.radius) || !(spec.radius > 0.0)) {
    throw std::invalid_argument("the axis lies on the neutral face: move it off the face by the radius to bend round");
  }
  const gp_Vec along = vector_of(spec.along);
  const gp_Vec away = vector_of(spec.away);
  if (!(along.Magnitude() > 0.0) || !(away.Magnitude() > 0.0)) {
    throw std::invalid_argument("the wrap needs an axis and a neutral face");
  }
  Frame f;
  f.along = gp_Dir(along);
  f.away = gp_Dir(away);
  if (std::abs(gp_Vec(f.along).Dot(gp_Vec(f.away))) > 1.0e-6) {
    throw std::invalid_argument("the axis is not parallel to the neutral face: pick an axis parallel to it");
  }
  // (At right angles exactly: away kept, along made square to it.)
  f.across = f.along.Crossed(f.away);
  f.along = f.away.Crossed(f.across);
  f.origin = point_of(spec.origin);
  f.radius = spec.radius;
  f.centre = f.origin.Translated(gp_Vec(f.away) * -f.radius);
  return f;
}

WrapExtent extent_of(const Shape& body, const Frame& f) {
  Bnd_Box box;
  // The tight box of the faces in the wrap's frame: the shape placed there
  // by a location (its B-rep shared, nothing written).
  BRepBndLib::AddOptimal(body.occt().Moved(TopLoc_Location(f.to_local())), box, false, false);
  if (box.IsVoid()) {
    throw std::invalid_argument("the body to wrap is empty");
  }
  double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  WrapExtent extent;
  extent.s = {x0, x1};
  extent.t = {y0, y1};
  extent.h = {z0, z1};
  return extent;
}

// The refusals of a body the map cannot wrap.
void require_wrappable(const WrapExtent& extent, const Frame& f) {
  if (f.radius + extent.h[0] <= kRelative * f.radius) {
    throw std::invalid_argument(
        "the body reaches the axis: move the axis farther from the neutral face, or pick the neutral face on the "
        "axis' side of the body");
  }
  if (extent.s[1] - extent.s[0] > 2.0 * kWrapPi * f.radius * (1.0 + kRelative)) {
    throw std::invalid_argument(
        "the body would wrap past one full turn: move the axis farther from the neutral face");
  }
}

// The surface a planar face is laid onto exactly, or none.
std::optional<detail::LaidFace> laid_face(const Frame& f, const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face);
  if (surface.GetType() != GeomAbs_Plane) {
    return std::nullopt;
  }
  const gp_Pln plane = surface.Plane();
  const gp_Dir normal = plane.Axis().Direction();
  double s = 0.0;
  double t = 0.0;
  double h = 0.0;
  f.local(plane.Location(), s, t, h);
  if (normal.IsParallel(f.away, kAngular)) {
    // At one h: the cylinder of radius R + h about the axis, at (s / R, t)
    // (its x the direction away, so its y is across and its z along).
    const double r = f.radius + h;
    if (!(r > 0.0)) {
      return std::nullopt;
    }
    const occ::handle<Geom_Surface> cylinder = new Geom_CylindricalSurface(gp_Ax3(f.centre, f.along, f.away), r);
    const Frame frame = f;
    return detail::LaidFace{cylinder, [frame](const gp_Pnt& p) {
                              double ps = 0.0;
                              double pt = 0.0;
                              double ph = 0.0;
                              frame.local(p, ps, pt, ph);
                              return gp_Pnt2d(ps / frame.radius, pt);
                            }};
  }
  if (normal.IsParallel(f.along, kAngular)) {
    // At one t: its own plane, at the parameters of each point's image.
    const occ::handle<Geom_Surface> same = new Geom_Plane(plane);
    const Frame frame = f;
    return detail::LaidFace{same, [frame, plane](const gp_Pnt& p) {
                              double u = 0.0;
                              double v = 0.0;
                              ElSLib::Parameters(plane, frame.wrapped(p), u, v);
                              return gp_Pnt2d(u, v);
                            }};
  }
  if (normal.IsParallel(f.across, kAngular)) {
    // At one s: moved rigidly, its parameters kept.
    const occ::handle<Geom_Surface> placed = BRep_Tool::Surface(face);
    if (placed.IsNull()) {
      return std::nullopt;
    }
    return detail::LaidFace{occ::down_cast<Geom_Surface>(placed->Transformed(f.rigid_at(s))), {}};
  }
  return std::nullopt;
}

// The s of every pole of a B-spline or a Bezier curve when they all have
// the same one (within `near`), or none.
template <class Curve>
std::optional<double> poles_at_one_s(const Curve& curve, const Frame& f, double near) {
  std::optional<double> found;
  for (int i = 1; i <= curve.NbPoles(); ++i) {
    double s = 0.0;
    double t = 0.0;
    double h = 0.0;
    f.local(curve.Pole(i), s, t, h);
    if (!found) {
      found = s;
    } else if (std::abs(s - *found) > near) {
      return std::nullopt;
    }
  }
  return found;
}

// The exact image of an edge's curve with the same parameters, or none: a
// line along the axis stays a line along it; a curve that lies at one s
// (in a plane across the neutral plane and along the axis) is moved
// rigidly.
occ::handle<Geom_Curve> laid_curve(const Frame& f, const occ::handle<Geom_Curve>& curve, double near) {
  occ::handle<Geom_Curve> basis = curve;
  for (occ::handle<Geom_TrimmedCurve> trimmed = occ::down_cast<Geom_TrimmedCurve>(basis); !trimmed.IsNull();
       trimmed = occ::down_cast<Geom_TrimmedCurve>(basis)) {
    basis = trimmed->BasisCurve();
  }
  std::optional<double> at_s;
  if (const occ::handle<Geom_Line> line = occ::down_cast<Geom_Line>(basis); !line.IsNull()) {
    const gp_Dir direction = line->Position().Direction();
    if (direction.IsParallel(f.along, kAngular)) {
      return occ::handle<Geom_Curve>(new Geom_Line(f.wrapped(line->Position().Location()), direction));
    }
    if (direction.IsNormal(f.across, kAngular)) {
      double s = 0.0;
      double t = 0.0;
      double h = 0.0;
      f.local(line->Position().Location(), s, t, h);
      at_s = s;
    }
  } else if (const occ::handle<Geom_Circle> circle = occ::down_cast<Geom_Circle>(basis); !circle.IsNull()) {
    if (circle->Position().Direction().IsParallel(f.across, kAngular)) {
      double s = 0.0;
      double t = 0.0;
      double h = 0.0;
      f.local(circle->Position().Location(), s, t, h);
      at_s = s;
    }
  } else if (const occ::handle<Geom_Ellipse> ellipse = occ::down_cast<Geom_Ellipse>(basis); !ellipse.IsNull()) {
    if (ellipse->Position().Direction().IsParallel(f.across, kAngular)) {
      double s = 0.0;
      double t = 0.0;
      double h = 0.0;
      f.local(ellipse->Position().Location(), s, t, h);
      at_s = s;
    }
  } else if (const occ::handle<Geom_BSplineCurve> spline = occ::down_cast<Geom_BSplineCurve>(basis);
             !spline.IsNull()) {
    at_s = poles_at_one_s(*spline, f, near);
  } else if (const occ::handle<Geom_BezierCurve> bezier = occ::down_cast<Geom_BezierCurve>(basis);
             !bezier.IsNull()) {
    at_s = poles_at_one_s(*bezier, f, near);
  }
  if (!at_s) {
    return {};
  }
  // The whole curve (a trimmed one with its trim): the same parameters.
  return occ::down_cast<Geom_Curve>(curve->Transformed(f.rigid_at(*at_s)));
}

} // namespace

WrapExtent wrap_extent(const Shape& body, const WrapBodySpec& spec) {
  return detail::run("wrap body", [&] { return extent_of(body, frame_of(spec)); });
}

ShapePtr wrap_body(const Shape& body, const WrapBodySpec& spec) {
  const Frame f = frame_of(spec);
  if (body.occt().IsNull()) {
    throw std::invalid_argument("there is no body to wrap");
  }
  if (detail::has_mesh_faces(body.occt())) {
    throw std::invalid_argument("a mesh body cannot be wrapped: convert it to a solid first");
  }
  return detail::run("wrap body", [&] {
    const WrapExtent extent = extent_of(body, f);
    require_wrappable(extent, f);
    // 1e-7 of the body's size (the extent's diagonal), at least 1e-7 mm.
    const double size = std::sqrt((extent.s[1] - extent.s[0]) * (extent.s[1] - extent.s[0]) +
                                  (extent.t[1] - extent.t[0]) * (extent.t[1] - extent.t[0]) +
                                  (extent.h[1] - extent.h[0]) * (extent.h[1] - extent.h[0]));
    const double tolerance = std::max(1.0e-7, 1.0e-7 * size);
    const Frame frame = f;
    const detail::SpaceMap map = [frame](const gp_Pnt& p) { return frame.wrapped(p); };
    const detail::LaidFaces faces = [frame](const TopoDS_Face& face) { return laid_face(frame, face); };
    const double near = std::max(1.0e-9, 1.0e-12 * size);
    const detail::LaidCurves curves = [frame, near](const occ::handle<Geom_Curve>& curve) {
      return laid_curve(frame, curve, near);
    };
    ShapePtr wrapped = detail::mapped_solid(body, map, faces, tolerance, curves);
    if (!wrapped) {
      throw std::runtime_error("the body could not be wrapped: its bent faces do not make a valid body");
    }
    return wrapped;
  });
}

} // namespace mitcad::geometry
