// SPDX-License-Identifier: MIT
// Port patch 7902 (mitcad#7902, follow-up of mitcad#7800): a section that ends on
// the axis in a tip, turned by less than a whole turn, offset with sharp joins.
//
// Where the tip stays in the offset, the face round it runs from the one flat end
// to the other in a degenerated edge. Without the patch its loop has none there:
// the offset is not done.
//
// Expected: of a quarter and of three quarters of a turn, each face but the flat
// ends moved, one valid closed shell of five faces with the turn's share of the
// whole turn's volume, the face at the tip with one degenerated edge as long as the
// turn. On an ellipse over a cone (the reported body), on a cone and on a ball,
// whose faces lie on other kinds of surface.
//
// And a flat end moved by 0.2, out and in: a valid body with the calculated volume, or
// not done. Moved out, the axis can come to lie inside the body, and the pole inside the
// face at the tip, which would need a seam.
//
// In all of them the edges meet at their ends: no vertex is wider than 0.001. A piece of a
// section missing at the pole was hidden in a vertex 0.1 wide, in a body the check passed.
//
// Every offset has a body of its own: the offset writes into its input.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_JoinType.hxx>
#include <Geom_Curve.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

const double kPi = std::acos(-1.0);

enum class Tip { ellipse, cone, ball };
enum class Moved { side_at_tip, bottom, outer_side, first_end, last_end };

struct Body {
  TopoDS_Shape shape;
  TopoDS_Face moved;
};

// The one face of the shape that the point lies on; null, and a failed check, otherwise.
// (By place: BRepPrimAPI_MakeRevol::Generated names no face for the bottom of a whole turn.
// A flat face has no copy of its edge there, and the edge then counts as not used.)
TopoDS_Face face_at(const TopoDS_Shape& shape, const gp_Pnt& point) {
  const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(point).Vertex();
  TopoDS_Face found;
  int count = 0;
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    const BRepExtrema_DistShapeShape distance(vertex, faces.Current());
    if (distance.IsDone() && distance.Value() < 1.0e-6) {
      found = TopoDS::Face(faces.Current());
      ++count;
    }
  }
  CHECK(count == 1);
  return count == 1 ? found : TopoDS_Face();
}

// The section on the X-Z plane: from the tip (0, 10) down the axis to -10, out
// along the bottom, up to z = 0 and back to the tip along an ellipse, a line or an
// arc; turned by `turn` about Z.
Body revolved(Tip tip, Moved moved, double turn) {
  const gp_Pnt top(0, 0, 10);
  const gp_Pnt foot(0, 0, -10);
  const double radius = tip == Tip::ball ? std::sqrt(15.0 * 15.0 - 5.0 * 5.0) : 15.0;
  const gp_Pnt bottom_corner(tip == Tip::ellipse ? 25.0 : radius, 0, -10);
  const gp_Pnt corner(radius, 0, 0);
  const TopoDS_Edge axis = BRepBuilderAPI_MakeEdge(top, foot).Edge();
  const TopoDS_Edge bottom = BRepBuilderAPI_MakeEdge(foot, bottom_corner).Edge();
  const TopoDS_Edge outer = BRepBuilderAPI_MakeEdge(bottom_corner, corner).Edge();
  TopoDS_Edge side;
  if (tip == Tip::cone) {
    side = BRepBuilderAPI_MakeEdge(corner, top).Edge();
  } else {
    // (with this normal the angle runs from X up to Z)
    const gp_Ax2 axes(gp_Pnt(0, 0, tip == Tip::ball ? -5.0 : 0.0), gp_Dir(0, -1, 0), gp_Dir(1, 0, 0));
    side = tip == Tip::ball
               ? BRepBuilderAPI_MakeEdge(gp_Circ(axes, 15.0), std::asin(5.0 / 15.0), 0.5 * kPi).Edge()
               : BRepBuilderAPI_MakeEdge(gp_Elips(axes, 15.0, 10.0), 0.0, 0.5 * kPi).Edge();
  }
  BRepBuilderAPI_MakeWire outline(axis, bottom, outer, side);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const gp_Ax1 about(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  // A point inside the moved face: on the section, turned half the way, or on a flat end.
  gp_Pnt on_moved(5, 0, -5);
  double angle = 0.5 * turn;
  switch (moved) {
  case Moved::side_at_tip: {
    double first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(side, first, last);
    on_moved = curve->Value(0.5 * (first + last));
    break;
  }
  case Moved::bottom:
    on_moved = gp_Pnt(0.5 * bottom_corner.X(), 0, -10);
    break;
  case Moved::outer_side:
    on_moved = gp_Pnt(0.5 * (bottom_corner.X() + radius), 0, -5);
    break;
  case Moved::first_end:
    angle = 0.0;
    break;
  case Moved::last_end:
    angle = turn;
    break;
  }
  on_moved.Rotate(about, angle);
  Body body;
  // (a whole turn by the constructor without an angle: closed, without flat ends)
  body.shape = turn >= 2.0 * kPi ? BRepPrimAPI_MakeRevol(face, about).Shape()
                                 : BRepPrimAPI_MakeRevol(face, about, turn).Shape();
  body.moved = face_at(body.shape, on_moved);
  return body;
}

// The body with one face moved by `distance`; null where the offset is not done.
TopoDS_Shape offset_of(Tip tip, Moved moved, double turn, double distance) {
  const Body body = revolved(tip, moved, turn);
  CHECK(port::valid(body.shape));
  if (body.moved.IsNull()) {
    return TopoDS_Shape(); // (a failed check already)
  }
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
    maker.Initialize(body.shape, 0.0, 1.0e-7, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.SetOffsetOnFace(body.moved, distance);
    maker.MakeOffsetShape();
    if (!maker.IsDone()) {
      std::printf("  not done (error %d)\n", static_cast<int>(maker.Error()));
      return TopoDS_Shape();
    }
    return maker.Shape();
  } catch (const Standard_Failure& failure) {
    std::printf("  the offset raised: %s\n", failure.what());
    return TopoDS_Shape();
  }
}

// The lengths, in the faces' parameters, of the degenerated edges.
double length_of_degenerated(const TopoDS_Shape& shape, int& count) {
  count = 0;
  double length = 0.0;
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    for (TopExp_Explorer edges(faces.Current(), TopAbs_EDGE); edges.More(); edges.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
      if (!BRep_Tool::Degenerated(edge)) {
        continue;
      }
      gp_Pnt2d from, to;
      BRep_Tool::UVPoints(edge, TopoDS::Face(faces.Current()), from, to);
      length += from.Distance(to);
      ++count;
    }
  }
  return length;
}

// The widest vertex.
double widest_vertex(const TopoDS_Shape& shape) {
  double widest = 0.0;
  for (TopExp_Explorer vertices(shape, TopAbs_VERTEX); vertices.More(); vertices.Next()) {
    widest = std::max(widest, BRep_Tool::Tolerance(TopoDS::Vertex(vertices.Current())));
  }
  return widest;
}

void check_shares(const char* what, Tip tip) {
  struct Case {
    const char* name;
    Moved moved;
    double distance;
  };
  for (const Case& c : {Case{"the side that ends in the tip", Moved::side_at_tip, 0.5},
                        Case{"the bottom", Moved::bottom, 1.0}, Case{"the side below", Moved::outer_side, 0.2}}) {
    const TopoDS_Shape whole = offset_of(tip, c.moved, 2.0 * kPi, c.distance);
    CHECK(port::valid(whole));
    if (whole.IsNull()) {
      continue;
    }
    const double volume = port::volume_of(whole);
    for (const double turn : {0.5 * kPi, 1.5 * kPi}) {
      std::printf("%s, %.0f degrees, %s %.1f out\n", what, turn * 180.0 / kPi, c.name, c.distance);
      const TopoDS_Shape part = offset_of(tip, c.moved, turn, c.distance);
      CHECK(port::valid(part));
      if (part.IsNull()) {
        continue;
      }
      const double expected = volume * turn / (2.0 * kPi);
      std::printf("  the volume %.5f, expected %.5f\n", port::volume_of(part), expected);
      CHECK(std::abs(port::volume_of(part) - expected) < 1.0e-3);
      CHECK(widest_vertex(part) < 1.0e-3);
      CHECK(port::count_of(part, TopAbs_FACE) == 5);
      CHECK(port::count_of(part, TopAbs_SHELL) == 1);
      CHECK(BRep_Tool::IsClosed(TopExp_Explorer(part, TopAbs_SHELL).Current()));
      int count = 0;
      CHECK(std::abs(length_of_degenerated(part, count) - turn) < 1.0e-6);
      CHECK(count == 1);
    }
  }
}

// The radius of the section at the height z.
double radius_at(Tip tip, double z) {
  const double foot = tip == Tip::ball ? std::sqrt(200.0) : 15.0;
  if (z <= 0.0) {
    return tip == Tip::ellipse ? 15.0 - z : foot;
  }
  switch (tip) {
  case Tip::ellipse:
    return 15.0 * std::sqrt(1.0 - z * z / 100.0);
  case Tip::ball:
    return std::sqrt(225.0 - (z + 5.0) * (z + 5.0));
  case Tip::cone:
    break;
  }
  return 15.0 - 1.5 * z;
}

// What a flat end takes in when it moves out by `distance`: the part of the whole turn
// between its plane and the moved one, on its side of the axis.
double slab_beside_an_end(Tip tip, double distance) {
  const auto between = [&](double from, double to) {
    constexpr int steps = 20000;
    double sum = 0.0;
    for (int i = 0; i < steps; ++i) {
      // (closer together towards the upper end: the radius falls steeply at the tip)
      const double a = 1.0 - static_cast<double>(i) / steps;
      const double b = 1.0 - static_cast<double>(i + 1) / steps;
      const double low = to - (to - from) * a * a;
      const double high = to - (to - from) * b * b;
      const double r = radius_at(tip, 0.5 * (low + high));
      const double area = r > distance ? 0.5 * (distance * std::sqrt(r * r - distance * distance) +
                                                r * r * std::asin(distance / r))
                                       : 0.25 * kPi * r * r;
      sum += area * (high - low);
    }
    return sum;
  };
  return between(-10.0, 0.0) + between(0.0, 10.0);
}

void check_flat_ends(const char* what, Tip tip) {
  constexpr double distance = 0.2;
  const double whole = port::volume_of(revolved(tip, Moved::bottom, 2.0 * kPi).shape);
  const double slab = slab_beside_an_end(tip, distance);
  for (const double turn : {0.5 * kPi, 1.5 * kPi}) {
    for (const Moved end : {Moved::first_end, Moved::last_end}) {
      for (const double sign : {1.0, -1.0}) {
        std::printf("%s, %.0f degrees, the %s end %.1f %s\n", what, turn * 180.0 / kPi,
                    end == Moved::first_end ? "first" : "last", distance, sign > 0.0 ? "out" : "in");
        const TopoDS_Shape part = offset_of(tip, end, turn, sign * distance);
        if (part.IsNull()) {
          continue; // (reported as not done)
        }
        const double expected = whole * turn / (2.0 * kPi) + sign * slab;
        std::printf("  the volume %.5f, expected %.5f\n", port::volume_of(part), expected);
        CHECK(port::valid(part));
        CHECK(std::abs(port::volume_of(part) - expected) < 1.0e-2);
        CHECK(widest_vertex(part) < 1.0e-3);
      }
    }
  }
}

void test_flat_ends_moved_beside_a_tip() {
  check_flat_ends("an ellipse over a cone", Tip::ellipse);
  check_flat_ends("a cone", Tip::cone);
  check_flat_ends("a ball", Tip::ball);
}

void test_ellipse_that_ends_in_a_tip() { check_shares("an ellipse over a cone", Tip::ellipse); }

void test_cone_that_ends_in_a_tip() { check_shares("a cone", Tip::cone); }

void test_ball_that_ends_in_a_tip() { check_shares("a ball", Tip::ball); }

} // namespace

MITCAD_PORT_TEST("7902", test_ellipse_that_ends_in_a_tip);
MITCAD_PORT_TEST("7902", test_cone_that_ends_in_a_tip);
MITCAD_PORT_TEST("7902", test_ball_that_ends_in_a_tip);
MITCAD_PORT_TEST("7902", test_flat_ends_moved_beside_a_tip);
