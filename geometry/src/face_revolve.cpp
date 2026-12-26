// SPDX-License-Identifier: MIT
#include "mitcad/geometry/face_revolve.hpp"

#include <algorithm>
#include <cmath>
#include <limits>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "history.hpp"
#include "mitcad/geometry/naming.hpp"
#include "sweep.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kTwoPi = 6.28318530717958647692;
// A turn up to an object (mitcad#5751) turns this much short of a full turn,
// as a revolution of sketch profiles does (revolve.cpp), so that it still
// has a far cap to check the target against.
constexpr double kAlmostFull = kTwoPi - 1.0e-3;

// Throws when the face crosses the axis (points on both sides of it in the
// face's plane: a face a turn of less than half or up to an object was not
// parted at the axis, saying how far it reaches past it, mitcad#5888), lies
// on it, or the axis passes through the face or is square to it.
void check_axis(const TopoDS_Face& face, const gp_Pln& plane, const gp_Ax1& axis, const std::string& name) {
  const gp_Dir normal = plane.Axis().Direction();
  const gp_Dir direction = axis.Direction();
  const double tolerance = 1.0e-6;
  if (std::abs(direction.Dot(normal)) < 1.0e-9) {
    // Parallel to the face's plane: every point on one side of the axis.
    const detail::AxisSides sides = detail::axis_sides(face, plane, axis);
    if (sides.straddles()) {
      throw std::invalid_argument(face_error(name,
                                             "the face reaches " + detail::overhang_text(sides.overhang()) +
                                                 " past the revolve axis; it can only turn less than half a turn",
                                             "face " + name + " crosses the revolve axis: " + sides.describe()));
    }
    if (sides.high - sides.low <= tolerance) {
      throw std::invalid_argument(
          face_error(name, "the face lies on the revolve axis", "face " + name + " lies on the revolve axis"));
    }
    return;
  }
  // The axis pierces the face's plane: not inside the face.
  const gp_Vec to_plane(axis.Location(), plane.Location());
  const double t = to_plane.Dot(gp_Vec(normal)) / direction.Dot(normal);
  const gp_Pnt pierce = axis.Location().Translated(gp_Vec(direction) * t);
  BRepClass_FaceClassifier classifier(face, pierce, tolerance);
  if (classifier.State() == TopAbs_IN) {
    throw std::invalid_argument(face_error(name, "the revolve axis passes through the face",
                                           "the revolve axis passes through face " + name));
  }
  // Square to the face, beside it or at its rim: nothing swept
  // (mitcad#6472), as for a sketch profile (revolve.cpp).
  if (detail::square_to_plane(normal, axis)) {
    throw std::invalid_argument(face_error(name, "the revolve axis is square to the face",
                                           "the revolve axis is square to face " + name));
  }
}

// The face turned by `angle` about the axis, its side faces named after the
// edges, the cap at the face `near` and the far one `far`.
ShapePtr named_revolution(const detail::SweepFace& face, const gp_Ax1& axis, double angle, const NameList& near,
                          const NameList& far) {
  BRepPrimAPI_MakeRevol maker(face.face, axis, angle);
  maker.Build();
  if (!maker.IsDone()) {
    throw std::runtime_error(face_error(face.regions.front(), "the revolution of the face failed",
                                        "the revolution of face " + face.regions.front() + " failed"));
  }
  detail::FaceNamer namer(maker.Shape());
  for (const auto& [edge, name] : face.edges) {
    namer.generated(maker, edge, name);
  }
  for (const std::string& name : near) {
    namer.add(maker.FirstShape(), name);
  }
  for (const std::string& name : far) {
    namer.add(maker.LastShape(), name);
  }
  return detail::with_swept_names(*namer.shape(), face.edges, axis, angle);
}

double signed_volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

} // namespace

ShapePtr revolve_face(const Shape& body, const FaceRevolveSpec& spec) {
  // Up to an object (mitcad#5751): one side, no offset, as a revolution of
  // sketch profiles.
  if (spec.target) {
    if (spec.angle2 || spec.target->offset != 0.0) {
      throw std::invalid_argument("a revolution up to an object has one side and no offset");
    }
  } else {
    detail::require_positive("revolve angle", spec.angle1);
  }
  if (spec.angle2) {
    detail::require_finite("second revolve angle", *spec.angle2);
    if (*spec.angle2 < 0.0) {
      throw std::invalid_argument("the second revolve angle must not be negative");
    }
  }
  const double total = spec.target ? kAlmostFull : spec.angle1 + spec.angle2.value_or(0.0);
  if (total > kTwoPi + 1.0e-9) {
    throw std::invalid_argument("the revolve angles add up to more than a full turn");
  }
  return detail::run("revolve face", [&] {
    const std::vector<int> found = body.find_faces(spec.face);
    if (found.empty()) {
      throw std::invalid_argument(no_face_error(spec.face));
    }
    if (found.size() > 1) {
      throw std::invalid_argument(face_error(
          spec.face, "the face is in " + std::to_string(found.size()) + " pieces; a revolution takes one face",
          spec.face + " names " + std::to_string(found.size()) + " faces; a revolution takes one face"));
    }
    const TopoDS_Face& face = body.face(found.front());
    TopLoc_Location location;
    if (BRep_Tool::Surface(face, location).IsNull()) {
      const std::string why = " has no surface (a mesh body's triangles): a revolution takes a planar face";
      throw std::invalid_argument(face_error(spec.face, "the face" + why, "face " + spec.face + why));
    }
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane) {
      throw std::invalid_argument(face_error(spec.face, "the face is not planar: a revolution takes a planar face",
                                             "face " + spec.face + " is not planar: a revolution takes a planar face"));
    }
    // A face across the axis line (mitcad#5888: an outline that leans a
    // little past the edge the face turns about) is parted there and its
    // parts swept apart, as sketch profiles are (revolve.cpp), for a turn
    // of less than half and up to an object; otherwise check_axis refuses
    // it, saying how far it reaches past the axis.
    const gp_Pln plane = surface.Plane();
    const double overhang = detail::axis_sides(face, plane, spec.axis).overhang();
    const bool parted = overhang > 0.0 && (spec.target || total < kPi - 1.0e-9);
    if (!parted) {
      check_axis(face, plane, spec.axis, spec.face);
    }

    // The face copied, so that the solid shares nothing with the body, its
    // edges named after the body's.
    const detail::InputCopy copy(face);
    detail::SweepFace sweep{TopoDS::Face(copy.shape()), {}, {spec.key}};
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
    TopExp::MapShapes(face, TopAbs_EDGE, edges);
    for (int i = 1; i <= edges.Extent(); ++i) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
      const std::optional<std::string> name = body.name_of_edge(edge);
      const std::string key = name ? *name : std::to_string(i - 1);
      sweep.edges.emplace_back(TopoDS::Edge(copy.of(edge)), face_name(spec.feature, "side", key));
    }

    const std::vector<detail::SweepFace> profiles =
        parted ? detail::split_across_axis({sweep}, plane, spec.axis, true) : std::vector<detail::SweepFace>{sweep};
    // The parts, each turned apart, fused (mitcad#5888); one face as it is.
    const auto joined = [&](const std::vector<ShapePtr>& solids) {
      if (solids.size() == 1) {
        return detail::finished(*solids.front(), "the revolution of the face");
      }
      return detail::finished(*detail::fused(solids, "the revolution of the face"), "the revolution of the face");
    };

    const NameList start{face_name(spec.feature, "start", spec.key)};
    const NameList end{face_name(spec.feature, "end", spec.key)};
    if (spec.target) {
      // Up to an object (mitcad#5751), as a revolution of sketch profiles
      // (revolve.cpp): almost a full turn, its far cap `unreached`, split
      // with the target's tool and kept up to the target (a body run
      // through: its last face), in the order of the turn's angles. A face
      // parted at the axis (mitcad#5888): each part so, while it reaches
      // the object within half a turn (a plane through the axis is reached
      // at the same angle by the parts on both sides).
      const std::string unreached = face_name(spec.feature, "unreached", spec.key);
      std::vector<ShapePtr> kept;
      for (detail::SweepFace part : profiles) {
        ShapePtr sweep_solid = named_revolution(part, spec.axis, kAlmostFull, start, {unreached});
        // A face looking against the turn sweeps an inside-out solid: the
        // other side of the face then.
        if (signed_volume(sweep_solid->occt()) < 0.0) {
          part.face = TopoDS::Face(part.face.Reversed());
          sweep_solid = named_revolution(part, spec.axis, kAlmostFull, start, {unreached});
        }
        const TopoDS_Shape tool =
            detail::target_tool(*spec.target, spec.axis.Direction(), detail::bounds_of(sweep_solid->occt()));
        kept.push_back(detail::trimmed(*sweep_solid, *spec.target, tool, spec.axis.Direction(), start.front(), end,
                                       unreached, false, &spec.axis));
        if (parted) {
          const double reached = detail::reached_turn(kept.back()->occt(), part.face, spec.axis);
          if (reached >= kPi - 1.0e-9) {
            throw std::invalid_argument(face_error(
                spec.face,
                "the face reaches " + detail::overhang_text(overhang) +
                    " past the revolve axis, and the turn up to the object is half a turn or more",
                "face " + spec.face + " crosses the revolve axis by " + std::to_string(overhang) +
                    " mm; a part of it reaches the object after " + std::to_string(reached * 180.0 / kPi) +
                    " degrees"));
          }
        }
      }
      return joined(kept);
    }

    // From the end of side two round to the end of side one, as a
    // revolution of sketch profiles turns.
    const bool two = spec.angle2.has_value();
    const bool full = total >= kTwoPi - 1.0e-9;
    const auto turned = [&](const detail::SweepFace& profile) {
      if (full) {
        return named_revolution(profile, spec.axis, kTwoPi, start, end);
      }
      gp_Trsf back;
      back.SetRotation(spec.axis, -spec.angle2.value_or(0.0));
      return named_revolution(two ? detail::transformed(profile, back) : profile, spec.axis, total,
                              two ? end : start, two ? start : end);
    };
    std::vector<ShapePtr> solids;
    for (detail::SweepFace part : profiles) {
      ShapePtr solid = turned(part);
      // A face looking against the turn sweeps an inside-out solid: the
      // other side of the face then.
      if (signed_volume(solid->occt()) < 0.0) {
        part.face = TopoDS::Face(part.face.Reversed());
        solid = turned(part);
      }
      solids.push_back(solid);
    }
    return joined(solids);
  });
}

} // namespace mitcad::geometry
