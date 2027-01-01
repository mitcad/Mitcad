// SPDX-License-Identifier: MIT
// A join of two bodies of which one lies wholly inside the other is the outer
// body alone (mitcad#8033). A cone standing in a cylinder with its base rim
// 0.01 mm from the cylinder's side, or on it, came out of the join as a second
// body inside the first, and 100 m and more from the origin the join was
// refused as leaving out part of a body. The same for a cylinder in a
// cylinder, a ball in a ball and a cone in a cone, with 0.01 mm of room and
// touching along a circle, along a line or in a point. Each pair is joined
// both ways round, and by the union that Combine makes.
//
// A case that fails says what the kernel's own union gives of the two bodies
// and where its classifier puts the inner one's vertices; the join's trace
// (MITCAD_BOOLEAN_TRACE, test_join_body_inside_another.cmake) says which path
// it took.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../src/union_groups.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/pattern.hpp"

namespace {

namespace g = mitcad::geometry;
using test::kPi;

constexpr double kRoom = 0.01; // mm, at every size

gp_Ax2 upright(double x, double y, double z) { return gp_Ax2(gp_Pnt(x, y, z), gp_Dir(0.0, 0.0, 1.0)); }

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int solids_in(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The volumes of the solids that the kernel's own union of the two has.
std::string kernels_union(const TopoDS_Shape& inner, const TopoDS_Shape& outer) {
  BRepAlgoAPI_Fuse fuse(outer, inner);
  if (fuse.HasErrors()) {
    return " errors";
  }
  std::string told;
  for (TopExp_Explorer it(fuse.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
    char text[64];
    std::snprintf(text, sizeof text, " %.9g mm3", volume_of(it.Current()));
    told += text;
  }
  return told.empty() ? " no solid" : told;
}

// What the kernel makes of the two bodies, for a case that failed; the first
// line of it is returned. Of a pair far from the origin also what it makes of
// the same two moved to it: where that is right, the distance is the cause.
std::string explain(const TopoDS_Shape& inner, const TopoDS_Shape& outer) {
  std::string told = "the kernel's union:" + kernels_union(inner, outer);
  const TopExp_Explorer first(inner, TopAbs_VERTEX);
  if (first.More()) {
    const gp_Pnt at = BRep_Tool::Pnt(TopoDS::Vertex(first.Current()));
    if (at.Distance(gp_Pnt(0.0, 0.0, 0.0)) > 50000.0) {
      gp_Trsf back;
      back.SetTranslation(gp_Vec(at, gp_Pnt(0.0, 0.0, 0.0)));
      const TopLoc_Location moved(back);
      told += ", at the origin:" + kernels_union(inner.Moved(moved), outer.Moved(moved));
    }
  }
  const bool inside = g::detail::lies_inside(g::Shape(inner), g::Shape(outer));
  told += inside ? ", inside by its points" : ", not inside by its points";
  std::fprintf(stderr, "  %s\n", told.c_str());
  BRepClass3d_SolidClassifier classifier(outer);
  for (TopExp_Explorer it(inner, TopAbs_VERTEX); it.More(); it.Next()) {
    const gp_Pnt at = BRep_Tool::Pnt(TopoDS::Vertex(it.Current()));
    classifier.Perform(at, 1.0e-7);
    std::fprintf(stderr, "  its vertex (%.12g, %.12g, %.12g): state %d (0 in, 1 out, 2 on)\n", at.X(), at.Y(),
                 at.Z(), static_cast<int>(classifier.State()));
  }
  return told;
}

// One valid body of the volume.
void check_body(const TopoDS_Shape& made, double volume) {
  CHECK(solids_in(made) == 1);
  CHECK(BRepCheck_Analyzer(made).IsValid());
  CHECK_NEAR_TOL(volume_of(made), volume, 1.0e-7);
}

// The join of `tool` with `target`: one body of both.
void check_join(const TopoDS_Shape& target, const TopoDS_Shape& tool, double volume) {
  const g::Shape body(target);
  const g::Shape added(tool);
  const g::BooleanResult joined = g::boolean(g::BooleanOp::Join, {&body}, added);
  CHECK(joined.touched == std::vector<bool>{true});
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() == 1) {
    CHECK((joined.pieces.front().sources == std::vector<std::size_t>{0}));
    check_body(joined.pieces.front().shape->occt(), volume);
  }
}

// The pairs that failed, a line each. They are printed again as the test's
// last lines: only the end of a long log is kept, and the traces of the joins
// after a failed one fill that.
std::vector<std::string> failed_pairs;

// Both joins of the pair and its union, each on its own. With `may_refuse` an
// error in words is as right as the body.
void check_pair(const std::string& what, const TopoDS_Shape& inner, const TopoDS_Shape& outer, double volume,
                bool may_refuse = false) {
  std::string wrong;
  const auto tried = [&](const char* how, const auto& check) {
    const int failed = test::failures;
    std::string error = "wrong body";
    try {
      check();
    } catch (const std::exception& failure) {
      error = failure.what();
      if (may_refuse && !error.empty()) {
        std::fprintf(stderr, "%s, %s, refused: %s\n", what.c_str(), how, error.c_str());
      } else {
        ++test::failures;
      }
    }
    if (test::failures != failed) {
      std::fprintf(stderr, "%s, %s: %s\n", what.c_str(), how, error.c_str());
      wrong += std::string("; ") + how + ": " + error.substr(0, 45);
    }
  };
  tried("inner to outer", [&] { check_join(outer, inner, volume); });
  tried("outer to inner", [&] { check_join(inner, outer, volume); });
  tried("their union", [&] {
    const g::Shape a(outer);
    const g::Shape b(inner);
    check_body(g::unite({&a, &b})->occt(), volume);
  });
  if (!wrong.empty()) {
    // (Listed before it is explained: that may throw too.)
    failed_pairs.push_back(what + wrong);
    failed_pairs.back() += "; " + explain(inner, outer);
  }
}

std::string sized(const char* what, double size) { return std::string(what) + ", size " + std::to_string(size); }

double cylinder_volume(double radius, double height) { return kPi * radius * radius * height; }

// The reported cone, base radius 30 at z = 0 and apex at z = 40, and the
// cylinder from z = -10 to z = 50, times `size`, about the vertical through
// (x, y, z).
TopoDS_Shape cone_at(double size, double x, double y, double z) {
  return BRepPrimAPI_MakeCone(upright(x, y, z), 30.0 * size, 0.0, 40.0 * size).Shape();
}

TopoDS_Shape cylinder_at(double radius, double size, double x, double y, double z) {
  return BRepPrimAPI_MakeCylinder(upright(x, y, z - 10.0 * size), radius, 60.0 * size).Shape();
}

void test_a_cone_in_a_cylinder() {
  for (const double s : {0.01, 1.0, 1000.0}) {
    const TopoDS_Shape cone = cone_at(s, 0.0, 0.0, 0.0);
    const double wide = 30.0 * s + kRoom;
    check_pair(sized("a cone in a cylinder, with room", s), cone, cylinder_at(wide, s, 0.0, 0.0, 0.0),
               cylinder_volume(wide, 60.0 * s));
    check_pair(sized("a cone in a cylinder, its rim on the side", s), cone,
               cylinder_at(30.0 * s, s, 0.0, 0.0, 0.0), cylinder_volume(30.0 * s, 60.0 * s));
  }
}

// The same 100 and 200 m from the origin, made there and moved there, and the
// cylinder 0.001 and 0.002 mm smaller than the cone's base: the rim stands out of it.
void test_far_from_the_origin() {
  for (const double far_away : {100000.0, 200000.0}) {
    const double x = 0.6 * far_away;
    const double y = 0.64 * far_away;
    const double z = 0.48 * far_away;
    gp_Trsf there;
    there.SetTranslation(gp_Vec(x, y, z));
    const TopLoc_Location moved(there);
    for (const double radius : {30.0, 29.999, 29.998}) {
      const double out = 30.0 - radius;
      // The rim's ring outside the cylinder: a triangle `out` wide and 4/3 of
      // that high, turned about the axis.
      const double volume = cylinder_volume(radius, 60.0) + 4.0 / 3.0 * kPi * out * out * (radius + out / 3.0);
      const std::string what = "a cone in a cylinder of radius " + std::to_string(radius) + ", " +
                               std::to_string(static_cast<int>(far_away)) + " mm from the origin";
      check_pair(what + ", made there", cone_at(1.0, x, y, z), cylinder_at(radius, 1.0, x, y, z), volume);
      check_pair(what + ", moved there", cone_at(1.0, 0.0, 0.0, 0.0).Moved(moved),
                 cylinder_at(radius, 1.0, 0.0, 0.0, 0.0).Moved(moved), volume);
      // (The kernel lost a part only with the inner body given first.)
      if (radius < 30.0) {
        const g::Shape cone(cone_at(1.0, x, y, z));
        const g::Shape cylinder(cylinder_at(radius, 1.0, x, y, z));
        const int failed = test::failures;
        try {
          check_body(g::unite({&cone, &cylinder})->occt(), volume);
        } catch (const std::exception& failure) {
          ++test::failures;
          failed_pairs.push_back(what + "; their union, the cone first: " + failure.what());
        }
        if (test::failures != failed) {
          std::fprintf(stderr, "check failed: %s; their union, the cone first\n", what.c_str());
        }
      }
    }
  }
}

void test_other_pairs() {
  for (const double s : {0.01, 1.0, 1000.0}) {
    const double r = 10.0 * s;
    // A cylinder in a longer one: with room all round, on its side all round,
    // and off its axis, touching along a line.
    const TopoDS_Shape post = BRepPrimAPI_MakeCylinder(upright(0.0, 0.0, 5.0 * s), r, 20.0 * s).Shape();
    check_pair(sized("a cylinder in a cylinder, with room", s), post,
               BRepPrimAPI_MakeCylinder(upright(0.0, 0.0, 0.0), r + kRoom, 30.0 * s).Shape(),
               cylinder_volume(r + kRoom, 30.0 * s));
    check_pair(sized("a cylinder in a cylinder, on its side all round", s), post,
               BRepPrimAPI_MakeCylinder(upright(0.0, 0.0, 0.0), r, 30.0 * s).Shape(), cylinder_volume(r, 30.0 * s));
    check_pair(sized("a cylinder in a cylinder, along a line", s), post,
               BRepPrimAPI_MakeCylinder(upright(-5.0 * s, 0.0, 0.0), 15.0 * s, 30.0 * s).Shape(),
               cylinder_volume(15.0 * s, 30.0 * s));

    // A ball in a ball: about one centre with room, and touching in a point.
    const TopoDS_Shape ball = BRepPrimAPI_MakeSphere(gp_Pnt(0.0, 0.0, 0.0), r).Shape();
    const auto ball_volume = [](double radius) { return 4.0 / 3.0 * kPi * radius * radius * radius; };
    check_pair(sized("a ball in a ball, with room", s), ball,
               BRepPrimAPI_MakeSphere(gp_Pnt(0.0, 0.0, 0.0), r + kRoom).Shape(), ball_volume(r + kRoom));
    check_pair(sized("a ball in a ball, in a point", s), ball,
               BRepPrimAPI_MakeSphere(gp_Pnt(-5.0 * s, 0.0, 0.0), 15.0 * s).Shape(), ball_volume(15.0 * s));

    // A low cone in a tall one of radius 20 at z = -20 and 10 at z = 0: the
    // low one's rim has room there, or lies on the side.
    const TopoDS_Shape tall = BRepPrimAPI_MakeCone(upright(0.0, 0.0, -20.0 * s), 20.0 * s, 0.0, 40.0 * s).Shape();
    const double tall_volume = kPi * 400.0 * s * s * 40.0 * s / 3.0;
    check_pair(sized("a cone in a cone, with room", s),
               BRepPrimAPI_MakeCone(upright(0.0, 0.0, 0.0), r - kRoom, 0.0, 15.0 * s).Shape(), tall, tall_volume);
    check_pair(sized("a cone in a cone, its rim on the side", s),
               BRepPrimAPI_MakeCone(upright(0.0, 0.0, 0.0), r, 0.0, 15.0 * s).Shape(), tall, tall_volume);
  }
}

// Bodies beside such a pair stay as they are: a second body that the tool's
// box meets and the tool does not, and a second solid of the tool.
void test_beside_others() {
  const g::Shape cylinder(cylinder_at(30.0, 1.0, 0.0, 0.0, 0.0));
  const g::Shape cone(cone_at(1.0, 0.0, 0.0, 0.0));
  // In the corner of the cone's box, outside the cylinder.
  const g::Shape beside(BRepPrimAPI_MakeBox(gp_Pnt(25.0, 25.0, 30.0), 10.0, 10.0, 5.0).Shape());
  const g::BooleanResult joined = g::boolean(g::BooleanOp::Join, {&cylinder, &beside}, cone);
  CHECK((joined.touched == std::vector<bool>{true, false}));
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() == 1) {
    CHECK((joined.pieces.front().sources == std::vector<std::size_t>{0}));
    check_body(joined.pieces.front().shape->occt(), cylinder_volume(30.0, 60.0));
  }

  BRep_Builder builder;
  TopoDS_Compound two;
  builder.MakeCompound(two);
  builder.Add(two, cone_at(1.0, 0.0, 0.0, 0.0));
  builder.Add(two, cone_at(1.0, 100.0, 0.0, 0.0));
  const g::Shape cones(two);
  g::BooleanResult both;
  try {
    both = g::boolean(g::BooleanOp::Join, {&cylinder}, cones);
  } catch (const std::exception& failure) {
    // (In lines with "check failed": the report of a failed test quotes
    // those, and not the traces round them.)
    ++test::failures;
    std::fprintf(stderr, "two cones: check failed: %s\n", failure.what());
    const TopoDS_Shape far_cone = cone_at(1.0, 100.0, 0.0, 0.0);
    std::fprintf(stderr, "two cones: check failed: the near one %s, the kernel's union of all:%s, without it:%s\n",
                 g::detail::lies_inside(cone, cylinder) ? "inside by its points" : "not inside by its points",
                 kernels_union(two, cylinder.occt()).c_str(), kernels_union(far_cone, cylinder.occt()).c_str());
    return;
  }
  CHECK(both.touched == std::vector<bool>{true});
  CHECK(both.pieces.size() == 2);
  std::vector<double> volumes;
  for (const g::BooleanPiece& piece : both.pieces) {
    volumes.push_back(volume_of(piece.shape->occt()));
  }
  std::sort(volumes.begin(), volumes.end());
  if (volumes.size() == 2) {
    CHECK_NEAR_TOL(volumes[0], 12000.0 * kPi, 1.0e-7);
    CHECK_NEAR_TOL(volumes[1], cylinder_volume(30.0, 60.0), 1.0e-7);
  }
}

// (W-599) A cylinder with a bore that runs through the cone in it, between the
// points of the cone that lies_inside asks: neither body holds the other, and
// their union has the bore filled as far as it lies in the cone. The join gives
// that or is refused, and never gives the bored cylinder as it was.
void test_a_bore_through_the_inner_one() {
  const double x = 16.2;
  const double y = 5.3;
  const double radius = 2.0;
  const TopoDS_Shape cone = cone_at(1.0, 0.0, 0.0, 0.0);
  const auto neither_holds = [&cone](const TopoDS_Shape& outer) {
    const g::Shape a(cone);
    const g::Shape b(outer);
    CHECK((g::detail::holders({&a, &b}) == std::vector<std::size_t>{0, 1}));
    CHECK((g::detail::holders({&b, &a}) == std::vector<std::size_t>{0, 1}));
  };
  // The cone is 40 - 4/3 r high at the distance r from its axis; the mean of r
  // over the bore's disc, as a series in (radius / distance)^2 (the next term
  // is 3e-9 of it).
  const double distance = std::hypot(x, y);
  const double q = radius * radius / (distance * distance);
  const double mean = distance * (1.0 + q / 8.0 + q * q / 192.0);
  const double filled = kPi * radius * radius * (40.0 - 4.0 / 3.0 * mean);
  for (const double room : {kRoom, 0.0}) {
    const double wide = 30.0 + room;
    const TopoDS_Shape bored =
        BRepAlgoAPI_Cut(cylinder_at(wide, 1.0, 0.0, 0.0, 0.0),
                        BRepPrimAPI_MakeCylinder(upright(x, y, -20.0), radius, 80.0).Shape())
            .Shape();
    const double bored_volume = cylinder_volume(wide, 60.0) - cylinder_volume(radius, 60.0);
    CHECK_NEAR_TOL(volume_of(bored), bored_volume, 1.0e-7);
    neither_holds(bored);
    check_pair("a cone in a bored cylinder, room " + std::to_string(room), cone, bored, bored_volume + filled, true);
  }
  // Far longer than the cone: evenly spaced points along the bore miss it.
  neither_holds(BRepAlgoAPI_Cut(BRepPrimAPI_MakeCylinder(upright(0.0, 0.0, -1000.0), 30.01, 2000.0).Shape(),
                                BRepPrimAPI_MakeCylinder(upright(x, y, -1010.0), radius, 2020.0).Shape())
                    .Shape());
  // A hollow that lies wholly inside the cone.
  neither_holds(BRepAlgoAPI_Cut(cylinder_at(30.01, 1.0, 0.0, 0.0, 0.0),
                                BRepPrimAPI_MakeSphere(gp_Pnt(x, y, 8.0), radius).Shape())
                    .Shape());
}

} // namespace

MITCAD_BUNDLED_TEST(join_body_inside_another) {
  test::guarded("test_a_cone_in_a_cylinder", test_a_cone_in_a_cylinder);
  test::guarded("test_far_from_the_origin", test_far_from_the_origin);
  test::guarded("test_other_pairs", test_other_pairs);
  test::guarded("test_beside_others", test_beside_others);
  test::guarded("test_a_bore_through_the_inner_one", test_a_bore_through_the_inner_one);
  for (const std::string& pair : failed_pairs) {
    std::fprintf(stderr, "check failed: %s\n", pair.c_str());
  }
  if (test::failures == 0) {
    std::puts("test_join_body_inside_another: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
