// SPDX-License-Identifier: MIT
// Roundings wider than strips that end in a point at both ends, each ball
// resting on its strip's far edge (mitcad#4251: a lamp shade's Fillet2,
// rebuilt from its numbers).
//
// A round wall, a tube of inner radius 22.3 and outer radius 22.7 about the
// z axis, z -12 to 4. On its outside a boss: the part of the disc of
// radius 2 about (0, 21) outside radius 22.4, z -10 to 0, joined (it stands
// 0.3 out of the wall at most). On its inside a pocket: the disc of radius
// 1.6 about (0, 20.8), z -9.6 to 0, cut (0.1 deep at most). The boss's top
// and bottom and the pocket's ceiling and floor are strips, each between
// two arcs that meet at both its ends. Rounded with 0.4: the boss's top
// edge (convex), the edge of its bottom with the wall, the pocket's edges
// with its ceiling and floor (concave). Each rounding is wider than its
// strip, so its ball, tangent to the face across the edge, rests on the
// strip's far edge: in the section x = 0 the boss's top rounding is the arc
// of the ball about (0, 22.6, -h) (h = sqrt(0.4^2 - 0.1^2)) from (0, 23, -h)
// to (0, 22.7, 0), the pocket's ceiling's the arc about (0, 22, -k)
// (k = sqrt(0.4^2 - 0.3^2)) from (0, 22.4, -k) to (0, 22.3, 0), and the
// others alike. Towards each strip's ends the ball comes up to the strip's
// plane, and the wall at the strip's ends cuts what the rounding adds or
// takes away: the pocket's ceiling and floor 0.006154 mm^3 each and the
// boss's bottom 0.044897 added, its top 0.046630 taken away, 0.010575 in
// all. (The design's stored bodies before and after differ by 0.011009; the
// import finds the replay's body the stored one within its tolerance.)
//
// Before, the rounding failed: the kernel cannot rest its ball on an edge,
// and the ways past narrow faces, which continue the strip's plane past its
// far edge (where the ball would touch it, 0.135 mm off the design's
// rounding), built none of the four (the design's fillet failed so). Those
// ways keep coming first (a groove's end cap, test_dressup_groove_end); the
// ball resting on the far edge is the fillet's last try. Built at last with
// booleans, the region touching the wall at the ball's ends widened the
// edges or left the strip.
//
// Checks: one valid closed solid, each rounding's face named after its
// edge, the points of the sections at x = 0 on the result's boundary with
// the material on their side, and the volume change.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kInner = 22.3;   // the wall's inside
constexpr double kOuter = 22.7;   // the wall's outside
constexpr double kRadius = 0.4;   // the rounding
// The body after the roundings less before them (mm^3), the import's sum of
// the four in the design.
constexpr double kChange = 0.010575;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

bool closed(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
    }
  }
  return solids == 1;
}

// The edge whose middle is at (x, y, z), its name; empty if none.
std::string edge_at(const Shape& body, double x, double y, double z) {
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(body.edge(e));
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (middle.Distance(gp_Pnt(x, y, z)) < 1e-6) {
      return body.edge_name(e);
    }
  }
  return {};
}

ShapePtr prism(const std::string& feature, const Region& region, double from, double to) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = {region};
  spec.direction = gp_Dir(0, 0, 1);
  spec.start = from;
  spec.end = to;
  return extrude(spec);
}

// The wall with the boss joined and the pocket cut.
ShapePtr wall() {
  const ShapePtr outside = prism("F1", circle_region(0, 0, kOuter), -12.0, 4.0);
  const ShapePtr inside = prism("F2", circle_region(0, 0, kInner), -13.0, 5.0);
  const ShapePtr tube = boolean(BooleanOp::Cut, {outside.get()}, *inside).pieces.at(0).shape;
  const ShapePtr disc = prism("F3", circle_region(0, 21.0, 2.0), -10.0, 0.0);
  const ShapePtr within = prism("F4", circle_region(0, 0, 22.4), -11.0, 1.0);
  const ShapePtr boss = boolean(BooleanOp::Cut, {disc.get()}, *within).pieces.at(0).shape;
  const ShapePtr bossed = boolean(BooleanOp::Join, {tube.get()}, *boss).pieces.at(0).shape;
  const ShapePtr pocket = prism("F5", circle_region(0, 20.8, 1.6), -9.6, 0.0);
  return boolean(BooleanOp::Cut, {bossed.get()}, *pocket).pieces.at(0).shape;
}

// The section x = 0 of one rounding: the ball's centre (y, z), its contact
// on the face across the edge and the far edge's point; whether the edge is
// concave (the rounding adds material, which then lies past the arc from
// the centre).
struct Section {
  const char* what;
  double cy, cz;
  double qy, qz;
  double py, pz;
  bool concave;
};

void rounded() {
  const ShapePtr body = wall();
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const std::vector<std::string> edges{
      edge_at(*body, 0, 23.0, 0.0),   // the boss's top edge
      edge_at(*body, 0, kOuter, -10.0), // its bottom's edge with the wall
      edge_at(*body, 0, 22.4, 0.0),   // the pocket's ceiling's edge
      edge_at(*body, 0, 22.4, -9.6),  // its floor's
  };
  for (const std::string& edge : edges) {
    CHECK(!edge.empty());
    if (edge.empty()) {
      return;
    }
  }
  ShapePtr made;
  try {
    made = fillet("F6", *body, edges, kRadius);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "strip rims: fails: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const TopoDS_Shape& shape = made->occt();
  CHECK(closed(shape));
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  for (const std::string& edge : edges) {
    bool named = false;
    for (int f = 0; f < made->face_count() && !named; ++f) {
      for (const std::string& name : made->face_names(f)) {
        named = named || name.rfind("F6:fillet(" + edge + ")", 0) == 0;
      }
    }
    if (!named) {
      std::fprintf(stderr, "strip rims: no rounding named after %s\n", edge.c_str());
    }
    CHECK(named);
  }
  // The sections at x = 0: points of each arc on the result's boundary,
  // the material past the arc (concave) or before it (convex).
  const double h = std::sqrt(kRadius * kRadius - 0.1 * 0.1);
  const double k = std::sqrt(kRadius * kRadius - 0.3 * 0.3);
  const Section sections[] = {
      {"boss top", 22.6, -h, 23.0, -h, 22.7, 0.0, false},
      {"boss bottom", 23.1, -10.0 - h, kOuter, -10.0 - h, 23.0, -10.0, true},
      {"pocket ceiling", 22.0, -k, 22.4, -k, kInner, 0.0, true},
      {"pocket floor", 22.0, -9.6 + k, 22.4, -9.6 + k, kInner, -9.6, true},
  };
  for (const Section& s : sections) {
    const double from = std::atan2(s.qz - s.cz, s.qy - s.cy);
    double to = std::atan2(s.pz - s.cz, s.py - s.cy);
    // (The shorter way round.)
    if (to - from > kPi) {
      to -= 2.0 * kPi;
    } else if (from - to > kPi) {
      to += 2.0 * kPi;
    }
    for (const double share : {0.25, 0.5, 0.75}) {
      const double angle = from + share * (to - from);
      const gp_Vec out(0.0, std::cos(angle), std::sin(angle));
      const gp_Pnt centre(0.0, s.cy, s.cz);
      const gp_Pnt on = centre.Translated(out * kRadius);
      BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(on).Vertex(), shape);
      const double off = distance.IsDone() ? distance.Value() : 1.0;
      const TopAbs_State past =
          BRepClass3d_SolidClassifier(shape, centre.Translated(out * (kRadius + 0.02)), 1e-7).State();
      const TopAbs_State before =
          BRepClass3d_SolidClassifier(shape, centre.Translated(out * (kRadius - 0.02)), 1e-7).State();
      if (off > 1e-5 || past != (s.concave ? TopAbs_IN : TopAbs_OUT) ||
          before != (s.concave ? TopAbs_OUT : TopAbs_IN)) {
        std::fprintf(stderr, "strip rims: %s at %.2f of the arc: %.3g off, past %d, before %d\n", s.what, share,
                     off, static_cast<int>(past), static_cast<int>(before));
      }
      CHECK(off <= 1e-5);
      CHECK(past == (s.concave ? TopAbs_IN : TopAbs_OUT));
      CHECK(before == (s.concave ? TopAbs_OUT : TopAbs_IN));
    }
  }
  const double change = volume_of(shape) - volume_of(body->occt());
  std::printf("strip rims: volume change %.9f, expected %.6f\n", change, kChange);
  CHECK_NEAR_TOL(change, kChange, 2e-5);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_strip_rim) {
  test::guarded("a boss's and a pocket's strips rounded with 0.4", test::rounded);
  if (test::failures == 0) {
    std::puts("test_fillet_strip_rim: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
