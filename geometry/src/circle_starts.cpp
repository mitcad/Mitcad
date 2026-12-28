// SPDX-License-Identifier: MIT
#include "circle_starts.hpp"

#include <cmath>
#include <optional>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <GeomAbs_CurveType.hxx>
#include <Precision.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Circ.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "framed_copies.hpp"

namespace mitcad::geometry::detail {
namespace {

constexpr double kTwoPi = 6.28318530717958647692;

// The kernel takes starts less than a tenth of the way round apart as the same
// (BRepFill_PipeShell::Prepare); a hair more, so that none at its limit is
// left turned.
constexpr double kTakenAsSame = 0.1001 * kTwoPi;

// A section that is one whole circle, as the frame carries it to the spine's
// end: the way from its center to its start there, and its axis.
struct Carried {
  gp_Circ circle; // where the section lies
  gp_Vec start;
  gp_Vec axis;
};

std::optional<Carried> carried_circle(const Spine& spine, const PipeMode& mode, const TopoDS_Wire& wire,
                                      double tolerance) {
  TopExp_Explorer edges(wire, TopAbs_EDGE);
  if (!edges.More()) {
    return std::nullopt;
  }
  const BRepAdaptor_Curve curve(TopoDS::Edge(edges.Current()));
  edges.Next();
  if (edges.More() || curve.GetType() != GeomAbs_Circle ||
      std::abs(curve.LastParameter() - curve.FirstParameter() - kTwoPi) > Precision::PConfusion()) {
    return std::nullopt;
  }
  const std::optional<gp_Trsf> move = carried_to_end(spine, mode, wire, tolerance);
  if (!move) {
    return std::nullopt;
  }
  Carried carried;
  carried.circle = curve.Circle();
  carried.start = gp_Vec(carried.circle.Location(), curve.Value(curve.FirstParameter())).Transformed(*move);
  carried.axis = gp_Vec(carried.circle.Axis().Direction()).Transformed(*move);
  return carried;
}

// The section's circle turned to start where `beside` does.
void match_start(NamedWire& section, Carried& own, const Carried& beside) {
  // (In a frame that lets them, the sections lean differently.)
  const gp_Vec target = beside.start - own.axis * beside.start.Dot(own.axis);
  if (target.Magnitude() <= Precision::Confusion()) {
    return;
  }
  const double turn = own.start.AngleWithRef(target, own.axis);
  if (std::abs(turn) >= kTakenAsSame || std::abs(turn) * own.circle.Radius() <= Precision::Confusion()) {
    return;
  }
  gp_Trsf rotation;
  rotation.SetRotation(own.circle.Axis(), turn);
  BRepBuilderAPI_Transform turned(section.wire, rotation, true);
  NamedWire matched;
  matched.wire = TopoDS::Wire(turned.Shape());
  for (const auto& [edge, name] : section.edges) {
    matched.edges.emplace_back(TopoDS::Edge(turned.ModifiedShape(edge)), name);
  }
  section = std::move(matched);
  own.start = target;
}

} // namespace

void match_circle_starts(const Spine& spine, const PipeMode& mode, std::vector<NamedWire>& sections, std::size_t kept,
                         double tolerance) {
  std::vector<std::optional<Carried>> circles;
  for (const NamedWire& section : sections) {
    circles.push_back(section.wire.IsNull() ? std::nullopt : carried_circle(spine, mode, section.wire, tolerance));
  }
  const auto match = [&](std::size_t i, std::size_t beside) {
    if (circles[i] && circles[beside]) {
      match_start(sections[i], *circles[i], *circles[beside]);
    }
  };
  for (std::size_t i = kept + 1; i < sections.size(); ++i) {
    match(i, i - 1);
  }
  for (std::size_t i = kept; i > 0; --i) {
    match(i - 1, i);
  }
}

} // namespace mitcad::geometry::detail
