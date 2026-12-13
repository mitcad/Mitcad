// SPDX-License-Identifier: MIT
// Two analytic roundings of one tangent chain that meet where their
// cylinders cross, across a slight crease of the face they roll on (port
// patch 4460, mitcad#4460), on a body built by MitCad's own extrusions and
// cut.
//
// A block x -20..0, y -40..20, z 0..20, its wall x = 0. Its bottom is z = 0
// up to a crease through the origin that runs back from the wall at 18
// degrees to it, along (-sin 18, -cos 18, 0); beyond the crease the bottom
// is a plane rising at 2.2 degrees away from it. The wall's bottom edges, one
// along y up to the origin and one on along the rising plane (a turn of 0.7
// degrees), are rounded with 4 as one tangent chain.
//
// The rounding along the bottom is a cylinder whose axis lies at x -4, z 4;
// the one along the rising plane a cylinder of the same radius whose axis
// rises with the plane; the axes cross at C, where the ball touches the
// wall, the bottom and the rising plane. The bodies stored in the .f3d files
// end both on the ellipse where the cylinders cross, in the plane through C
// that halves the angle between the axes: from the wall at Pw down to the
// bottom at Q, where the first cylinder's contact on the bottom ends. The
// second cylinder's contact on the rising plane runs back past that plane to
// K on the crease, and from Q to K the bottom cuts that cylinder. Before the
// patch the geometry kernel ran the first rounding on until its contact
// reached the crease and the second one back until its contact did, the two
// overlapping by half a millimetre and joined by the tolerance of their
// edges: none of the joint's corners was a vertex.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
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

// The volume the rounding takes: the geometry kernel's own rounding of the
// same body in the OCCT lab (case 4460-synthetic-joint-across-crease).
constexpr double kTaken = 214.621;

const double kC18 = std::cos(18.0 * kPi / 180.0);
const double kS18 = std::sin(18.0 * kPi / 180.0);
// The slope of the rising plane.
const double kSlope = std::tan(2.2 * kPi / 180.0);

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

// The block: its section on the plane y = -40 (x across, z up), extruded 60
// along +y.
ShapePtr block() {
  Region region;
  region.name = "r{l1,l2,l3,l4}";
  region.loops.push_back(Loop{{line("l1", -20.0, 0.0, 0.0, 0.0), line("l2", 0.0, 0.0, 0.0, 20.0),
                               line("l3", 0.0, 20.0, -20.0, 20.0), line("l4", -20.0, 20.0, -20.0, 0.0)}});
  ExtrudeSpec spec;
  spec.feature = "F1";
  spec.frame.origin = gp_Pnt(0.0, -40.0, 0.0);
  spec.frame.x_axis = gp_Dir(1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.direction = gp_Dir(0.0, 1.0, 0.0);
  spec.regions = {region};
  spec.start = 0.0;
  spec.end = 60.0;
  return extrude(spec);
}

// The material under the rising plane: its section across the crease (s
// along (-cos 18, sin 18, 0), away from the crease on the rising side, and
// z), from 100 back along the crease, extruded 200 along it.
ShapePtr wedge() {
  Region region;
  region.name = "r{w1,w2,w3,w4}";
  region.loops.push_back(Loop{{line("w1", 0.0, 0.0, 60.0, 60.0 * kSlope), line("w2", 60.0, 60.0 * kSlope, 60.0, -1.0),
                               line("w3", 60.0, -1.0, 0.0, -1.0), line("w4", 0.0, -1.0, 0.0, 0.0)}});
  ExtrudeSpec spec;
  spec.feature = "F2";
  spec.frame.origin = gp_Pnt(100.0 * kS18, 100.0 * kC18, 0.0);
  spec.frame.x_axis = gp_Dir(-kC18, kS18, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.direction = gp_Dir(-kS18, -kC18, 0.0);
  spec.regions = {region};
  spec.start = 0.0;
  spec.end = 200.0;
  return extrude(spec);
}

// The wall's bottom edges: on the plane x = 0, below z 1.
std::vector<std::string> wall_bottom_edges(const Shape& body) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    bool on_wall = true;
    double ymin = 1e9;
    double ymax = -1e9;
    double zmax = -1e9;
    for (int i = 0; i <= 8; ++i) {
      const gp_Pnt p =
          curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 8.0);
      on_wall = on_wall && std::abs(p.X()) < 1e-6;
      ymin = std::min(ymin, p.Y());
      ymax = std::max(ymax, p.Y());
      zmax = std::max(zmax, p.Z());
    }
    if (on_wall && zmax < 1.0 && ymax - ymin > 1.0) {
      names.push_back(body.edge_name(e));
    }
  }
  return names;
}

// The corners of the joint, worked out. C lies on the bottom rounding's axis
// (x -4, z 4) at 4 from the rising plane; the axes run along a1 = (0 1 0)
// and a2 = (0, 1, slope sin 18) normalised. Pw = C - 4 x; Q on the bottom
// contact (x -4, z 0) in the plane through C normal to a1 + a2; K on the
// rising plane's contact (the axis C + t a2 moved by -4 m, m its upward
// normal) at z = 0.
struct Corners {
  gp_Pnt wall, bottom, crease;
  double yc = 0.0;
};

Corners corners() {
  const double root = std::sqrt(1.0 + kSlope * kSlope);
  const double sc = 4.0 * (1.0 - root) / kSlope;
  const double yc = (sc - 4.0 * kC18) / kS18;
  const double a2n = std::sqrt(1.0 + std::pow(kSlope * kS18, 2));
  const double a2y = 1.0 / a2n;
  const double a2z = kSlope * kS18 / a2n;
  const double yq = yc + 4.0 * a2z / (1.0 + a2y);
  const double mx = kSlope * kC18 / root;
  const double my = -kSlope * kS18 / root;
  const double mz = 1.0 / root;
  const double t = -(4.0 - 4.0 * mz) / a2z;
  Corners c;
  c.wall = gp_Pnt(0.0, yc, 4.0);
  c.bottom = gp_Pnt(-4.0, yq, 0.0);
  c.crease = gp_Pnt(-4.0 - 4.0 * mx, yc + t * a2y - 4.0 * my, 0.0);
  c.yc = yc;
  return c;
}

double nearest_vertex(const TopoDS_Shape& shape, const gp_Pnt& point) {
  double nearest = 1e9;
  for (TopExp_Explorer ex(shape, TopAbs_VERTEX); ex.More(); ex.Next()) {
    nearest = std::min(nearest, BRep_Tool::Pnt(TopoDS::Vertex(ex.Current())).Distance(point));
  }
  return nearest;
}

double lowest_z(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  return box.IsVoid() ? 0.0 : box.CornerMin().Z();
}

// The largest tolerance of the edges and vertices lying wholly within the
// box about the joint (x from -6, y within 3 of C's, z below 5).
double joint_tolerance(const TopoDS_Shape& shape, double yc) {
  double worst = 0.0;
  for (const TopAbs_ShapeEnum type : {TopAbs_EDGE, TopAbs_VERTEX}) {
    for (TopExp_Explorer ex(shape, type); ex.More(); ex.Next()) {
      Bnd_Box box;
      BRepBndLib::Add(ex.Current(), box, false);
      if (box.IsVoid() || box.CornerMin().X() < -6.0 || box.CornerMin().Y() < yc - 3.0 ||
          box.CornerMax().Y() > yc + 3.0 || box.CornerMax().Z() > 5.0) {
        continue;
      }
      worst = std::max(worst, type == TopAbs_EDGE ? BRep_Tool::Tolerance(TopoDS::Edge(ex.Current()))
                                                  : BRep_Tool::Tolerance(TopoDS::Vertex(ex.Current())));
    }
  }
  return worst;
}

void test_joint_across_crease() {
  const ShapePtr box = block();
  const ShapePtr cut = wedge();
  CHECK(box != nullptr && cut != nullptr);
  if (!box || !cut) {
    return;
  }
  const BooleanResult made = boolean(BooleanOp::Cut, {box.get()}, *cut);
  CHECK(made.pieces.size() == 1);
  if (made.pieces.size() != 1) {
    return;
  }
  const ShapePtr body = made.pieces.front().shape;
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const std::vector<std::string> edges = wall_bottom_edges(*body);
  std::printf("  %zu wall bottom edges\n", edges.size());
  CHECK(edges.size() == 2);
  if (edges.empty()) {
    return;
  }
  const ShapePtr rounded = fillet("F3", *body, edges, 4.0);
  CHECK(rounded != nullptr);
  if (!rounded) {
    return;
  }
  const TopoDS_Shape& result = rounded->occt();
  const Corners c = corners();
  const double off_wall = nearest_vertex(result, c.wall);
  const double off_bottom = nearest_vertex(result, c.bottom);
  const double off_crease = nearest_vertex(result, c.crease);
  const double taken = volume_of(body->occt()) - volume_of(result);
  std::printf("  rounded: %d faces, taken %.4f (the kernel's %.3f), lowest z %.3g, joint tolerance %.3g, "
              "corners %.3g %.3g %.3g off\n",
              count_of(result, TopAbs_FACE), taken, kTaken, lowest_z(result), joint_tolerance(result, c.yc),
              off_wall, off_bottom, off_crease);
  CHECK(count_of(result, TopAbs_SOLID) == 1);
  CHECK(BRepCheck_Analyzer(result).IsValid());
  // (The joint's corners where the cylinders cross: on the wall, on the
  // bottom, and where the bottom's cut of the second one reaches the crease.)
  CHECK(off_wall <= 1e-6);
  CHECK(off_bottom <= 1e-6);
  CHECK(off_crease <= 1e-6);
  // (Nothing below the bottom, and no edge about the joint bridging a gap.)
  CHECK(lowest_z(result) > -1e-6);
  CHECK(joint_tolerance(result, c.yc) <= 1e-4);
  CHECK(std::abs(taken - kTaken) <= 1e-3 * kTaken);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_joint_across_crease) {
  test::guarded("test_joint_across_crease", test::test_joint_across_crease);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
