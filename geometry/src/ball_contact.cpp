// SPDX-License-Identifier: MIT
#include "ball_contact.hpp"

#include <algorithm>
#include <cmath>
#include <limits>
#include <utility>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cone.hxx>
#include <gp_Circ.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <gp_Vec.hxx>

namespace mitcad::geometry::detail {
namespace {

constexpr double kPi = 3.14159265358979323846;
// Points tried on the circle where a ball touches a surface all round.
constexpr int kRound = 48;

struct Ball {
  ShapePtr shape;
  gp_Pnt center;
  double radius = 0.0;
};

// The ball `solid` is: every face on one sphere, together all of it; none
// for another solid.
std::optional<Ball> ball_of(const ShapePtr& solid) {
  Ball ball;
  double area = 0.0;
  for (int f = 0; f < solid->face_count(); ++f) {
    const BRepAdaptor_Surface surface(solid->face(f), false);
    if (surface.GetType() != GeomAbs_Sphere) {
      return std::nullopt;
    }
    const gp_Sphere sphere = surface.Sphere();
    if (f == 0) {
      ball.center = sphere.Location();
      ball.radius = sphere.Radius();
    } else if (ball.center.Distance(sphere.Location()) > 1.0e-7 || std::abs(ball.radius - sphere.Radius()) > 1.0e-7) {
      return std::nullopt;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(solid->face(f), props);
    area += std::abs(props.Mass());
  }
  const double whole = 4.0 * kPi * ball.radius * ball.radius;
  if (!(ball.radius > 0.0) || std::abs(area - whole) > 1.0e-6 * whole) {
    return std::nullopt;
  }
  // (The material inside the sphere, not a hollow of its shape.)
  GProp_GProps props;
  BRepGProp::VolumeProperties(solid->occt(), props);
  const double volume = whole * ball.radius / 3.0;
  if (std::abs(props.Mass() - volume) > 1.0e-6 * volume) {
    return std::nullopt;
  }
  ball.shape = solid;
  return ball;
}

// The distance of `point` from `shape`; none where it cannot be measured.
std::optional<double> distance_from(const gp_Pnt& point, const TopoDS_Shape& shape) {
  const BRepExtrema_DistShapeShape measure(BRepBuilderAPI_MakeVertex(point).Vertex(), shape);
  if (!measure.IsDone() || measure.NbSolution() == 0) {
    return std::nullopt;
  }
  return measure.Value();
}

struct Clearance {
  double nearest = std::numeric_limits<double>::infinity(); // no point of the face is nearer
  bool touches = false;                                     // a point of the face lies within the contact
};

// How near `face` comes to the centre of `ball`. A centre with a whole
// circle or sphere of nearest points (on a torus's middle circle, a
// cylinder's axis, at a sphere's centre) has no nearest point the kernel
// finds: the distance is the surface's own there, and points round it tell
// whether the face is there. None on surfaces whose distance is found by a
// search.
std::optional<Clearance> clearance(const Ball& ball, const TopoDS_Face& face, double contact) {
  const BRepAdaptor_Surface surface(face, false);
  std::optional<gp_Circ> round;
  double nearest = 0.0;
  switch (surface.GetType()) {
  case GeomAbs_Plane:
    break;
  case GeomAbs_Cylinder: {
    const gp_Cylinder cylinder = surface.Cylinder();
    if (gp_Lin(cylinder.Axis()).Distance(ball.center) <= contact) {
      nearest = cylinder.Radius();
      round = gp_Circ(gp_Ax2(ball.center, cylinder.Axis().Direction()), nearest);
    }
    break;
  }
  case GeomAbs_Torus: {
    const gp_Torus torus = surface.Torus();
    if (torus.MinorRadius() >= torus.MajorRadius()) {
      return std::nullopt;
    }
    const gp_Vec from(torus.Location(), ball.center);
    const gp_Vec axis(torus.Axis().Direction());
    const gp_Vec out = from - axis * from.Dot(axis);
    if (out.Magnitude() <= contact) {
      return std::nullopt;
    }
    const gp_Vec middle = out.Normalized() * torus.MajorRadius();
    if ((from - middle).Magnitude() <= contact) {
      nearest = torus.MinorRadius();
      round = gp_Circ(gp_Ax2(ball.center, gp_Dir(axis.Crossed(out))), nearest);
    }
    break;
  }
  case GeomAbs_Cone: {
    if (gp_Lin(surface.Cone().Axis()).Distance(ball.center) <= contact) {
      return std::nullopt;
    }
    break;
  }
  case GeomAbs_Sphere: {
    if (surface.Sphere().Location().Distance(ball.center) <= contact) {
      return std::nullopt;
    }
    break;
  }
  default:
    return std::nullopt;
  }
  Clearance out;
  if (!round) {
    const std::optional<double> measured = distance_from(ball.center, face);
    if (!measured) {
      return std::nullopt;
    }
    out.nearest = *measured;
    out.touches = std::abs(*measured - ball.radius) <= contact;
    return out;
  }
  out.nearest = nearest;
  if (std::abs(nearest - ball.radius) <= 2.0 * contact) {
    for (int k = 0; k < kRound && !out.touches; ++k) {
      const double angle = 2.0 * kPi * k / kRound;
      const gp_Pnt on = round->Location().Translated(
          (gp_Vec(round->XAxis().Direction()) * std::cos(angle) + gp_Vec(round->YAxis().Direction()) * std::sin(angle)) *
          round->Radius());
      const std::optional<double> off = distance_from(on, face);
      if (!off) {
        return std::nullopt;
      }
      out.touches = *off <= contact;
    }
  }
  return out;
}

} // namespace

std::optional<BooleanResult> balls_touching(const std::vector<const Shape*>& targets, const Shape& tool,
                                            double contact) {
  std::vector<Ball> balls;
  // (A tool with faces besides balls is told by its first other face.)
  for (int f = 0; f < tool.face_count(); ++f) {
    if (BRepAdaptor_Surface(tool.face(f), false).GetType() != GeomAbs_Sphere) {
      return std::nullopt;
    }
  }
  for (const ShapePtr& solid : solids(tool)) {
    std::optional<Ball> ball = ball_of(solid);
    if (!ball) {
      return std::nullopt;
    }
    balls.push_back(std::move(*ball));
  }
  if (balls.empty()) {
    return std::nullopt;
  }
  BooleanResult result;
  result.touched.assign(targets.size(), false);
  for (std::size_t t = 0; t < targets.size(); ++t) {
    const Shape& target = *targets[t];
    std::vector<Bnd_Box> boxes(static_cast<std::size_t>(target.face_count()));
    Bnd_Box whole;
    for (int f = 0; f < target.face_count(); ++f) {
      Bnd_Box& box = boxes[static_cast<std::size_t>(f)];
      BRepBndLib::Add(target.face(f), box, false);
      whole.Add(box);
    }
    for (const Ball& ball : balls) {
      Bnd_Box near;
      near.Set(ball.center);
      near.Enlarge(ball.radius + 2.0 * contact);
      if (whole.IsOut(near)) {
        continue;
      }
      for (int f = 0; f < target.face_count(); ++f) {
        if (boxes[static_cast<std::size_t>(f)].IsOut(near)) {
          continue;
        }
        const std::optional<Clearance> clear = clearance(ball, target.face(f), contact);
        if (!clear || clear->nearest < ball.radius - contact) {
          return std::nullopt;
        }
        result.touched[t] = result.touched[t] || clear->touches;
      }
      if (BRepClass3d_SolidClassifier(target.occt(), ball.center, contact).State() != TopAbs_OUT) {
        return std::nullopt;
      }
    }
  }
  if (std::none_of(result.touched.begin(), result.touched.end(), [](bool touched) { return touched; })) {
    return std::nullopt;
  }
  for (std::size_t t = 0; t < targets.size(); ++t) {
    if (result.touched[t]) {
      result.pieces.push_back({std::make_shared<Shape>(*targets[t]), {t}});
    }
  }
  for (const Ball& ball : balls) {
    result.pieces.push_back({ball.shape, {}});
  }
  return result;
}

} // namespace mitcad::geometry::detail
