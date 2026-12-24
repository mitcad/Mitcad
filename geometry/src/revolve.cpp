// SPDX-License-Identifier: MIT
#include "mitcad/geometry/revolve.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>
#include <limits>
#include <stdexcept>
#include <string>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Lin.hxx>
#include <TopoDS.hxx>

#include "face_join.hpp"
#include "history.hpp"
#include "sweep.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kTwoPi = 6.28318530717958647692;
// A target sweep turns this much short of a full turn, so that it still has
// a far cap to check the target against.
constexpr double kAlmostFull = kTwoPi - 1.0e-3;

// Throws when a profile crosses the axis (points on both sides of it: one
// that a turn of less than half was not parted at the axis, saying how far
// it reaches past it, mitcad#5888), or the axis passes through a profile.
void check_axis(const std::vector<detail::SweepFace>& faces, const Frame& frame, const gp_Ax1& axis) {
  const gp_Dir normal = frame.normal();
  const gp_Dir direction = axis.Direction();
  const double tolerance = 1.0e-6;
  if (std::abs(direction.Dot(normal)) < 1.0e-9) {
    // Parallel to the sketch plane: every point on one side of the axis.
    const gp_Pln plane(frame.origin, normal);
    for (const detail::SweepFace& face : faces) {
      const detail::AxisSides sides = detail::axis_sides(face.face, plane, axis);
      if (sides.straddles()) {
        throw std::invalid_argument(placed_error(
            "a profile reaches " + detail::overhang_text(sides.overhang()) +
                " past the revolve axis; it can only turn less than half a turn",
            "profile " + face.regions.front() + " crosses the revolve axis: " + sides.describe()));
      }
      if (sides.high - sides.low <= tolerance) {
        throw std::invalid_argument(placed_error("a profile lies on the revolve axis",
                                                 "profile " + face.regions.front() + " lies on the revolve axis"));
      }
    }
    return;
  }
  // The axis pierces the sketch plane: not inside a profile.
  const gp_Vec to_plane(axis.Location(), frame.origin);
  const double t = to_plane.Dot(gp_Vec(normal)) / direction.Dot(normal);
  const gp_Pnt pierce = axis.Location().Translated(gp_Vec(direction) * t);
  for (const detail::SweepFace& face : faces) {
    BRepClass_FaceClassifier classifier(face.face, pierce, tolerance);
    if (classifier.State() == TopAbs_IN) {
      throw std::invalid_argument(placed_error("the revolve axis passes through a profile",
                                               "the revolve axis passes through profile " + face.regions.front()));
    }
  }
  // Square to the sketch plane: every point turns within that plane, so the
  // turn sweeps no volume. Its "solid" is flat (all its faces in one plane,
  // the sides built from circles about the axis), and a boolean with it
  // did not return (mitcad#5352: a replay's guessed origin axis).
  if (std::abs(direction.Dot(normal)) > 1.0 - 1.0e-9) {
    throw std::invalid_argument(placed_error("the revolve axis is square to the profile's plane",
                                             "the revolve axis is square to the plane of profile " +
                                                 faces.front().regions.front()));
  }
}

// The direction a planar face looks in (its normal with the face's orientation).
gp_Dir looking(const TopoDS_Face& face) {
  gp_Dir normal = BRepAdaptor_Surface(face).Plane().Axis().Direction();
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  return normal;
}

ShapePtr named_revolution(const detail::SweepFace& face, const gp_Ax1& axis, double angle,
                          const NameList& near, const NameList& far) {
  BRepPrimAPI_MakeRevol maker(face.face, axis, angle);
  maker.Build();
  if (!maker.IsDone()) {
    throw std::runtime_error(
        placed_error("the revolution of a profile failed", "the revolution of " + face.regions.front() + " failed"));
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

} // namespace

namespace detail {

// Parting a profile across the revolve axis (mitcad#5888), shared by the
// revolutions of sketch profiles and of body faces (face_revolve.cpp).

double AxisSides::overhang() const { return straddles() ? std::min(-low, high) : 0.0; }

std::string AxisSides::describe() const {
  char text[192];
  std::snprintf(text, sizeof text, "it reaches %.6g mm past it (%.6g mm on one side, %.6g mm on the other)",
                overhang(), -low, high);
  return text;
}

AxisSides axis_sides(const TopoDS_Face& face, const gp_Pln& plane, const gp_Ax1& axis) {
  AxisSides sides;
  const gp_Dir normal = plane.Axis().Direction();
  if (std::abs(axis.Direction().Dot(normal)) >= 1.0e-9) {
    return sides;
  }
  const gp_Vec across = gp_Vec(axis.Direction()).Crossed(gp_Vec(normal));
  sides.low = std::numeric_limits<double>::infinity();
  sides.high = -std::numeric_limits<double>::infinity();
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
    for (int i = 0; i <= 16; ++i) {
      const double t = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 16.0;
      const double side = gp_Vec(axis.Location(), curve.Value(t)).Dot(across);
      sides.low = std::min(sides.low, side);
      sides.high = std::max(sides.high, side);
    }
  }
  if (sides.low > sides.high) {
    sides.low = 0.0;
    sides.high = 0.0;
  }
  return sides;
}

std::string overhang_text(double millimetres) {
  char text[32];
  std::snprintf(text, sizeof text, "%.2f", millimetres);
  std::string out = text;
  if (out == "0.00" && millimetres > 0.0) {
    // Two digits after the zeros, as decimals: %g gives a very small length
    // an exponent (mitcad#6110). 12 decimals are far below any overhang
    // (AxisSides::straddles).
    const int decimals = std::min(12, 1 - static_cast<int>(std::floor(std::log10(millimetres))));
    std::snprintf(text, sizeof text, "%.*f", decimals, millimetres);
    out = text;
  }
  while (!out.empty() && out.back() == '0') {
    out.pop_back();
  }
  if (!out.empty() && out.back() == '.') {
    out.pop_back();
  }
  // A no-break space before the unit (U+00A0 in UTF-8).
  return out + "\xC2\xA0mm";
}

std::vector<SweepFace> split_across_axis(const std::vector<SweepFace>& input, const gp_Pln& plane,
                                         const gp_Ax1& axis, bool body_face) {
  const gp_Dir normal = plane.Axis().Direction();
  const auto straddles = [&](const SweepFace& face) { return axis_sides(face.face, plane, axis).straddles(); };
  if (!std::any_of(input.begin(), input.end(), straddles)) {
    return input;
  }
  // (Faces that touch are one face already: their solids, fused where they
  // share a surface, can lose each other.)
  std::vector<SweepFace> result;
  for (const SweepFace& face : input) {
    if (!straddles(face)) {
      result.push_back(face);
      continue;
    }
    // The axis line in the plane of the profile, past its ends.
    Bnd_Box box;
    BRepBndLib::Add(face.face, box);
    const double size = std::sqrt(box.SquareExtent()) + 1.0;
    const gp_Pnt on_plane = axis.Location().Translated(
        gp_Vec(normal) * -gp_Vec(plane.Location(), axis.Location()).Dot(gp_Vec(normal)));
    const gp_Pnt centre = box.IsVoid() ? on_plane : gp_Pnt((box.CornerMin().XYZ() + box.CornerMax().XYZ()) / 2.0);
    const double at = gp_Vec(on_plane, centre).Dot(gp_Vec(axis.Direction()));
    const gp_Pnt from = on_plane.Translated(gp_Vec(axis.Direction()) * (at - 2.0 * size));
    const TopoDS_Edge line = BRepBuilderAPI_MakeEdge(gp_Lin(from, axis.Direction()), 0.0, 4.0 * size).Edge();
    BRepAlgoAPI_Splitter splitter;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(face.face);
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(line);
    splitter.SetArguments(arguments);
    splitter.SetTools(tools);
    splitter.SetNonDestructive(true);
    detail::build(splitter);
    if (!splitter.IsDone() || splitter.HasErrors()) {
      const std::string said =
          std::string(body_face ? "the face" : "a profile") + " could not be parted at the revolve axis";
      const std::string named = std::string(body_face ? "face " : "profile ") + face.regions.front() +
                                " could not be parted at the revolve axis";
      throw std::runtime_error(body_face ? face_error(face.regions.front(), said, named) : placed_error(said, named));
    }
    std::vector<std::pair<TopoDS_Edge, std::string>> named;
    for (const auto& [edge, name] : face.edges) {
      NCollection_List<TopoDS_Shape> images = splitter.Modified(edge);
      if (images.IsEmpty() && !splitter.IsDeleted(edge)) {
        images.Append(edge);
      }
      for (const TopoDS_Shape& image : images) {
        named.emplace_back(TopoDS::Edge(image), name);
      }
    }
    for (TopExp_Explorer f(splitter.Shape(), TopAbs_FACE); f.More(); f.Next()) {
      SweepFace part{TopoDS::Face(f.Current()), {}, face.regions};
      // A part looks the way the profile does (a swept face looking the other way
      // is an inside-out solid, which fuses with its neighbours wrongly).
      if (looking(part.face).Dot(looking(face.face)) < 0.0) {
        part.face = TopoDS::Face(part.face.Reversed());
      }
      for (TopExp_Explorer e(part.face, TopAbs_EDGE); e.More(); e.Next()) {
        for (const auto& [image, name] : named) {
          if (image.IsSame(e.Current())) {
            part.edges.emplace_back(TopoDS::Edge(e.Current()), name);
          }
        }
      }
      result.push_back(std::move(part));
    }
  }
  return result;
}

double reached_turn(const TopoDS_Shape& solid, const TopoDS_Face& part, const gp_Ax1& axis) {
  const gp_Vec along(axis.Direction());
  const auto radial = [&](const gp_Pnt& point) {
    const gp_Vec from(axis.Location(), point);
    return from - along * from.Dot(along);
  };
  // The part's side of the axis: from the axis to the centre of its area.
  GProp_GProps props;
  BRepGProp::SurfaceProperties(part, props);
  gp_Vec u = radial(props.CentreOfMass());
  if (u.Magnitude() < 1.0e-9) {
    return 0.0;
  }
  u.Normalize();
  const gp_Vec w = along.Crossed(u);
  const auto samples = [](const TopoDS_Shape& shape, const std::function<void(const gp_Pnt&)>& at) {
    for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      for (int i = 0; i <= 16; ++i) {
        at(curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 16.0));
      }
    }
  };
  const auto angle = [&](const gp_Pnt& point, double& out) {
    const gp_Vec v = radial(point);
    if (v.Magnitude() < 1.0e-6) {
      return false;
    }
    out = std::atan2(v.Dot(w), v.Dot(u));
    return true;
  };
  // How far the part's own points lie off that direction (none when the
  // axis lies in its plane).
  double spread = 0.0;
  samples(part, [&](const gp_Pnt& point) {
    double a = 0.0;
    if (angle(point, a)) {
      spread = std::max(spread, std::abs(a));
    }
  });
  double reached = 0.0;
  samples(solid, [&](const gp_Pnt& point) {
    double a = 0.0;
    if (!angle(point, a)) {
      return;
    }
    if (a < -spread - 1.0e-6) {
      a += kTwoPi;
    }
    reached = std::max(reached, a);
  });
  return reached;
}

} // namespace detail

ShapePtr revolve(const RevolveSpec& spec) {
  if (spec.regions.empty()) {
    throw std::invalid_argument("no profiles to revolve");
  }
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
  return detail::run("revolve", [&] {
    // Regions that touch are one face first. Revolved apart and fused, two
    // parts of one surface (a cone a shared edge cut in two) are merged
    // back into one face by the fuse's simplification, which built that
    // face wrong: the solid came out 2.6 % too big. One face revolves
    // exactly, and no shared face is left for the fuse to merge.
    std::vector<detail::SweepFace> faces = detail::region_faces(spec.feature, spec.frame, spec.regions);
    if (faces.size() > 1) {
      faces = detail::merged(faces);
    }
    // A profile across the axis line is parted there and its parts swept
    // apart, for a turn of less than half, and up to an object (mitcad#5888:
    // each part trimmed where it reaches the object, which must then be
    // less than half a turn away); otherwise check_axis refuses it.
    const gp_Pln plane(spec.frame.origin, spec.frame.normal());
    double overhang = 0.0;
    if (spec.target || total < kPi - 1.0e-9) {
      for (const detail::SweepFace& face : faces) {
        overhang = std::max(overhang, detail::axis_sides(face.face, plane, spec.axis).overhang());
      }
      faces = detail::split_across_axis(faces, plane, spec.axis, false);
    }
    check_axis(faces, spec.frame, spec.axis);
    const bool two = spec.angle2.has_value();
    const bool full = !spec.target && total >= kTwoPi - 1.0e-9;
    gp_Trsf back;
    back.SetRotation(spec.axis, -spec.angle2.value_or(0.0));
    std::vector<ShapePtr> parts;
    for (const detail::SweepFace& face : faces) {
      const NameList start = detail::cap_names(spec.feature, "start", face);
      const NameList end = detail::cap_names(spec.feature, "end", face);
      if (spec.target) {
        const std::string unreached = face_name(spec.feature, "unreached", face.regions.front());
        const ShapePtr sweep = named_revolution(face, spec.axis, total, start, {unreached});
        const TopoDS_Shape tool =
            detail::target_tool(*spec.target, spec.axis.Direction(), detail::bounds_of(sweep->occt()));
        // (Through a body to its last face, mitcad#539: its pieces in the
        // order of the turn.)
        parts.push_back(detail::trimmed(*sweep, *spec.target, tool, spec.axis.Direction(),
                                        start.front(), end, unreached, false, &spec.axis));
        // Parted at the axis: the parts turned half a turn or more would
        // overlap.
        if (overhang > 0.0 && detail::reached_turn(parts.back()->occt(), face.face, spec.axis) >= kPi - 1.0e-9) {
          throw std::invalid_argument(placed_error(
              "a profile reaches " + detail::overhang_text(overhang) +
                  " past the revolve axis, and the turn up to the object is half a turn or more",
              "profile " + face.regions.front() + " crosses the revolve axis by " + std::to_string(overhang) +
                  " mm; a part of it reaches the object only after half a turn or more"));
        }
      } else if (full) {
        parts.push_back(named_revolution(face, spec.axis, kTwoPi, start, end));
      } else {
        // From the end of side two round to the end of side one.
        parts.push_back(named_revolution(two ? detail::transformed(face, back) : face, spec.axis,
                                         total, two ? end : start, two ? start : end));
      }
    }
    // (The faces on one surface joined, as after an extrusion: a profile
    // side along two sketch lines that run on one another, one ending where
    // the other starts on the same line, revolved into two pieces of one
    // plane, cylinder or cone where the bodies stored in files keep one
    // face, mitcad#4831.)
    return detail::join_same_surfaces(detail::finished(*detail::fused(parts, "the revolution"), "the revolution"));
  });
}

} // namespace mitcad::geometry
