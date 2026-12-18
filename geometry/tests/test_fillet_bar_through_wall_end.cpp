// SPDX-License-Identifier: MIT
// A rounding whose contact leaves its wall across a convex edge short of
// the chain's end, where the wall's next edge runs into the end vertex
// tangent to the rounding's other face (port patch 4314, mitcad#4314), on a
// body built by MitCad's own extrusions and join.
//
// A block behind the wall y = 0 (its front, facing -y): its underside is
// z = -6 up to x = 5, then a plane rising to z = -5 at x = 32; its top is
// z = 25. A bar 9 wide (z -6 to 21, its four long edges rounded with 4, a
// 1 mm flat strip between the bottom roundings) runs from inside the block
// slantwise out through the wall along (-0.2824, -0.9593, 0). The concave
// edges where the wall meets the bar's side towards +x (a vertical line and
// the two roundings' curves) are rounded with 3 as one tangent chain.
//
// At the bottom the chain ends at the vertex V where the bar's rounding
// comes tangent to the bottom z = -6. The wall's bottom edges are convex:
// E1 with the rising underside, from x 32 down to x 5, and E2 with the
// bottom, from x 5 to V; E2 runs into V tangent to the bar's rounding. The
// ball's contact on the wall reaches E1 at x 7.696, short of V. The bodies
// stored in the .f3d files (mitcad#4304's design, the same geometry) roll
// the ball on over the wall's plane past V until its contact on the bar's
// rounding reaches the bottom, and cut the rounding by the rising
// underside's plane and then the bottom's, through the point where the line
// of the underside's edge with the bottom, prolonged past x 5, crosses the
// rounding: both faces grow up to the cut. Before the patch the geometry
// kernel rolled the ball on E1 and E2 and the rounding vanished at V, where
// its build failed; the way past narrow faces then ran the chain on past V
// and left a stub of material under the bar's other rounding.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The volume the rounding adds: the geometry kernel's own rounding of the
// same body in the OCCT lab (case 4314-synthetic-bar-through-wall, a box
// with its long edges rounded, turned and joined: the same body).
constexpr double kAdded = 143.54;

// The bar's direction and the side the rounded edges are on (its +x side).
const gp_Dir kAlong(-0.2824, -0.9593, 0.0);
const gp_Dir kSide(0.9593, -0.2824, 0.0);

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer ex(shape, type); ex.More(); ex.Next()) {
    ++n;
  }
  return n;
}

Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

Segment arc(const std::string& name, double cx, double cy, double radius, double from, double to) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Arc;
  s.center = gp_Pnt2d(cx, cy);
  s.radius = radius;
  s.start_angle = from;
  s.end_angle = to;
  return s;
}

// The block: its outline on the plane y = 0 (x across, z up), extruded 20
// along +y.
ShapePtr block() {
  Region region;
  region.name = "r{l1,l2,l3,l4,l5}";
  region.loops.push_back(Loop{{line("l1", -20.0, -6.0, 5.0, -6.0), line("l2", 5.0, -6.0, 32.0, -5.0),
                               line("l3", 32.0, -5.0, 32.0, 25.0), line("l4", 32.0, 25.0, -20.0, 25.0),
                               line("l5", -20.0, 25.0, -20.0, -6.0)}});
  ExtrudeSpec spec;
  spec.feature = "F1";
  spec.frame.origin = gp_Pnt(0.0, 0.0, 0.0);
  spec.frame.x_axis = gp_Dir(1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.direction = gp_Dir(0.0, 1.0, 0.0);
  spec.regions = {region};
  spec.start = 0.0;
  spec.end = 20.0;
  return extrude(spec);
}

// The bar: its section (9 wide, z -6 to 21, the corners rounded with 4) on
// the plane at right angles to its direction through its back end, 16
// behind the point where its middle line lies (2.0388, 0.1412), extruded
// 30 along its direction.
ShapePtr bar() {
  const double q = 0.5 * kPi;
  Region region;
  region.name = "r{b1,b2,b3,b4,b5,b6,b7,b8}";
  region.loops.push_back(Loop{{line("b1", -0.5, -6.0, 0.5, -6.0), arc("b2", 0.5, -2.0, 4.0, -q, 0.0),
                               line("b3", 4.5, -2.0, 4.5, 17.0), arc("b4", 0.5, 17.0, 4.0, 0.0, q),
                               line("b5", 0.5, 21.0, -0.5, 21.0), arc("b6", -0.5, 17.0, 4.0, q, 2.0 * q),
                               line("b7", -4.5, 17.0, -4.5, -2.0), arc("b8", -0.5, -2.0, 4.0, 2.0 * q, 3.0 * q)}});
  ExtrudeSpec spec;
  spec.feature = "F2";
  spec.frame.origin = gp_Pnt(gp_Pnt(1.56 + 0.5 * 0.9593, 0.5 * 0.2824, 0.0).XYZ() - 16.0 * kAlong.XYZ());
  spec.frame.x_axis = kSide;
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.direction = kAlong;
  spec.regions = {region};
  spec.start = 0.0;
  spec.end = 30.0;
  return extrude(spec);
}

// The edges where the wall (y = 0) meets the bar's side towards +x: on the
// wall's plane, within x 0.5..9.5, not horizontal.
std::vector<std::string> wall_edges(const Shape& body) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    bool on_wall = true;
    double xmin = 1e9;
    double xmax = -1e9;
    double zmin = 1e9;
    double zmax = -1e9;
    for (int i = 0; i <= 8; ++i) {
      const gp_Pnt p =
        curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 8.0);
      on_wall = on_wall && std::abs(p.Y()) < 1e-6;
      xmin = std::min(xmin, p.X());
      xmax = std::max(xmax, p.X());
      zmin = std::min(zmin, p.Z());
      zmax = std::max(zmax, p.Z());
    }
    if (on_wall && xmin > 0.5 && xmax < 9.5 && zmax - zmin > 1e-3) {
      names.push_back(body.edge_name(e));
    }
  }
  return names;
}

double lowest_z(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  return box.IsVoid() ? 0.0 : box.CornerMin().Z();
}

// The largest tolerance of the edges and vertices lying wholly within the
// box about the bottom end (x -1..8, y -4..0.5, z below -5.4).
double end_tolerance(const TopoDS_Shape& shape) {
  double worst = 0.0;
  for (const TopAbs_ShapeEnum type : {TopAbs_EDGE, TopAbs_VERTEX}) {
    for (TopExp_Explorer ex(shape, type); ex.More(); ex.Next()) {
      Bnd_Box box;
      BRepBndLib::Add(ex.Current(), box, false);
      if (box.IsVoid() || box.CornerMin().X() < -1.0 || box.CornerMax().X() > 8.0 || box.CornerMin().Y() < -4.0 ||
          box.CornerMax().Y() > 0.5 || box.CornerMax().Z() > -5.4) {
        continue;
      }
      worst = std::max(worst, type == TopAbs_EDGE ? BRep_Tool::Tolerance(TopoDS::Edge(ex.Current()))
                                                  : BRep_Tool::Tolerance(TopoDS::Vertex(ex.Current())));
    }
  }
  return worst;
}

// The distance from `point` to the nearest vertex of `shape`.
double nearest_vertex(const TopoDS_Shape& shape, const gp_Pnt& point) {
  double nearest = 1e9;
  for (TopExp_Explorer ex(shape, TopAbs_VERTEX); ex.More(); ex.Next()) {
    nearest = std::min(nearest, BRep_Tool::Pnt(TopoDS::Vertex(ex.Current())).Distance(point));
  }
  return nearest;
}

bool inside(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

// Writes `shape` as `<folder>/<name>.brep` when MITCAD_BAR_WALL_BREP_DIR
// names a folder (for looking at a failing step's body).
void write_step(const TopoDS_Shape& shape, const char* name) {
  std::string folder;
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_BAR_WALL_BREP_DIR") == 0 && value != nullptr) {
    folder = value;
    std::free(value);
  }
#else
  const char* value = std::getenv("MITCAD_BAR_WALL_BREP_DIR");
  if (value != nullptr) {
    folder = value;
  }
#endif
  if (folder.empty()) {
    return;
  }
  const std::string path = folder + "/" + name + ".brep";
  std::printf("  wrote %s: %s\n", path.c_str(), BRepTools::Write(shape, path.c_str()) ? "yes" : "no");
}

void test_bar_rounded_into_wall() {
  const ShapePtr wall = block();
  const ShapePtr beam = bar();
  CHECK(wall != nullptr && beam != nullptr);
  if (!wall || !beam) {
    return;
  }
  const BooleanResult joined = boolean(BooleanOp::Join, {wall.get()}, *beam);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return;
  }
  const ShapePtr body = joined.pieces.front().shape;
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  write_step(body->occt(), "body");
  const std::vector<std::string> edges = wall_edges(*body);
  std::printf("  %zu wall edges\n", edges.size());
  CHECK(edges.size() == 3);
  if (edges.empty()) {
    return;
  }
  const ShapePtr made = fillet("F3", *body, edges, 3.0);
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const TopoDS_Shape& result = made->occt();
  write_step(result, "rounded");
  const double added = volume_of(result) - volume_of(body->occt());
  // The rounding's end at the bottom: where the contact leaves the wall on
  // E1, the line of the underside's edge with the bottom prolonged, and
  // where the contact on the bar's rounding reaches the bottom.
  const gp_Pnt corners[] = {gp_Pnt(7.6956, 0.0, -5.90016), gp_Pnt(5.0, -0.67025, -6.0), gp_Pnt(1.63615, -3.0, -6.0)};
  double off = 0.0;
  for (const gp_Pnt& corner : corners) {
    off = std::max(off, nearest_vertex(result, corner));
  }
  const bool stub = inside(result, gp_Pnt(-2.0, -1.8, -5.8));
  std::printf("  rounded: %d faces, added %.4f (the kernel's %.2f), lowest z %.6f, end tolerance %.3g, end corners "
              "%.3g off, stub %d\n",
              count_of(result, TopAbs_FACE), added, kAdded, lowest_z(result), end_tolerance(result), off,
              stub ? 1 : 0);
  CHECK(count_of(result, TopAbs_SOLID) == 1);
  CHECK(BRepCheck_Analyzer(result).IsValid());
  // (Nothing below the bottom: the rounding ends on its plane, and nothing
  // left past the cut under the bar's other rounding.)
  CHECK(lowest_z(result) > -6.0 - 1e-6);
  CHECK(!stub);
  // (The end's corners where the stored designs have them, and tight.)
  CHECK(off <= 1e-3);
  CHECK(end_tolerance(result) <= 1e-3);
  CHECK(std::abs(added - kAdded) <= 0.01 * kAdded);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_bar_through_wall_end) {
  test::guarded("test_bar_rounded_into_wall", test::test_bar_rounded_into_wall);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
