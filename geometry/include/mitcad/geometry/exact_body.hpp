// SPDX-License-Identifier: MIT
#pragma once

// A solid given face by face with the edges its faces share (mitcad#6787):
// the model works out every surface, curve and corner (a board folded along
// a curved line: planes and cones that meet in a sharp crease), and the
// faces are put together as given. Nothing is sewn, fitted or intersected.
// Lengths are millimetres, angles radians.

#include <array>
#include <string>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

enum class ExactCurveKind { Line, Circle, Cubic };

// Line: `origin` + t `direction`. Circle: about `direction` through
// `origin`, from `x_axis`, of `radius`. Cubic: pieces through `points` at the
// rising `params` with the derivatives `tangents`.
struct ExactCurve {
  ExactCurveKind kind = ExactCurveKind::Line;
  gp_Pnt origin{};
  gp_Dir direction{0, 0, 1};
  gp_Dir x_axis{1, 0, 0};
  double radius = 0;
  std::vector<double> params{};
  std::vector<gp_Pnt> points{};
  std::vector<gp_Vec> tangents{};
};

struct ExactEdge {
  ExactCurve curve{};
  double first = 0;
  double last = 0;
  std::array<int, 2> vertices{0, 0};
};

enum class ExactSurfaceKind { Plane, Cylinder, Cone, Ruled };

// Plane: `axis` its normal. Cylinder and Cone: about `axis` through
// `origin`; a cone has `radius` there and grows along the axis. Ruled:
// straight between two cubic rails at the same `params`, v from `first` to
// `last`.
struct ExactSurface {
  ExactSurfaceKind kind = ExactSurfaceKind::Plane;
  gp_Pnt origin{};
  gp_Dir axis{0, 0, 1};
  gp_Dir x_axis{1, 0, 0};
  double radius = 0;
  double half_angle = 0;
  std::vector<double> params{};
  std::array<std::vector<gp_Pnt>, 2> points{};
  std::array<std::vector<gp_Vec>, 2> tangents{};
  double first = 0;
  double last = 0;
};

// An edge of a loop with its curve on the face's surface at the edge's
// parameters: none (no params) on a plane; two params: straight between two
// points; else cubic pieces as ExactCurve's.
struct ExactUse {
  int edge = 0;
  bool reversed = false;
  std::vector<double> params{};
  std::vector<gp_Pnt2d> points{};
  std::vector<gp_Vec2d> tangents{};
};

// A face: its loops run with the face on their left seen against the
// surface's own normal; `reversed` when the outside lies against it.
struct ExactFace {
  std::string name{};
  ExactSurface surface{};
  std::vector<std::vector<ExactUse>> loops{};
  bool reversed = false;
};

struct ExactBodySpec {
  std::vector<gp_Pnt> vertices{};
  std::vector<ExactEdge> edges{};
  std::vector<ExactFace> faces{};
  // How far an edge may lie from its vertices and its faces.
  double tolerance = 0;
};

// The solid the faces enclose, each face named by its name. Throws when an
// edge lies further than the tolerance from a vertex or a face of it, when
// an edge is not shared by exactly two faces' loops, and when OCCT's checker
// refuses the solid.
ShapePtr exact_body(const ExactBodySpec& spec);

} // namespace mitcad::geometry
