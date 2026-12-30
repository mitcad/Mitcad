// SPDX-License-Identifier: MIT
// The rounding of a boss's foot where an arm's side walls end tangentially at
// the boss (mitcad#7517): the walls end there after it too, on both sides.
//
// A boss of radius 10 about (0, 75) stands through the end of an arm 5 thick
// (z 12 to 17) whose side walls close in and touch the boss's circle at
// (+-9.9778, 75.6667). Its foot on the arm's underside is rounded with 2.
// The underside comes to a point at both ends of the foot, so the rounding is
// wider than the face beside it there. Where the geometry kernel cannot build
// that directly, the rounding is built on the body with the underside
// continued past the walls (detail::fill_overflow), and the space filled is
// cut out again.
//
// Past the arm's end the walls' planes lie outside the boss's circle again,
// and the underside continued also fills the sliver between the two. The
// rounding ran on under it to the end of the box it was looked for in, 2.5
// past the arm, and only what lies past the wall's plane was cut away: 0.39
// mm3 stayed on a side, the wall drawn out to it.
//
// That way is run here itself, each of its searches, whether or not the
// kernel builds the direct rounding: which of the two a body takes changes
// with the kernel. The fillet as a whole is held to the same shape.
//
// Not every search fills the sliver: with the foot's edges together the
// space past the two pointed ends is looked for first, and that lies outside
// the walls' planes only. Each edge apart fills it, and there the points no
// result may hold (Cutouts::open_space) have to be told.
//
// The fillet as a whole also on a boss that ends 2 under the arm, as far down
// as the rounding reaches: the kernel's direct rounding of that body was not
// valid when this was written, and is since port patch 7535 (mitcad#7535).

#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <optional>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/cutouts.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/query.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kBoss = 10.0;    // the boss's radius
constexpr double kCentre = 75.0;  // its axis, y
constexpr double kUnder = 12.0;   // the arm's underside, z
constexpr double kTop = 17.0;     // the arm's top, z
constexpr double kBall = 2.0;     // the rounding
// Where the walls touch the boss's circle: a radius that leans 1 in 15.
const double kTouchY = kCentre + kBoss / 15.0;
const double kTouchX = kBoss * std::sqrt(1.0 - 1.0 / 225.0);
// What lies between the ball and the corner of the boss's side and the
// underside, within the walls and up to where they touch the boss: worked out
// apart from the program, by an integral of the ball's sections (mitcad#7535).
constexpr double kAdded = 24.57509;

// The boss's ends, z: well past the rounding, and just as far as it reaches.
struct Boss {
  double bottom;
  double top;
};
constexpr Boss kLong = {6.0, 25.0};
constexpr Boss kShort = {10.0, 19.0};

// The arm from y 48 to its end and the boss, one body.
ShapePtr arm_with_boss(const Boss& ends) {
  const double lean = std::tan(std::asin(1.0 / 15.0));
  const double wide = kTouchX + (kTouchY - 48.0) * lean;
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-wide, 48, kUnder));
  outline.Add(gp_Pnt(wide, 48, kUnder));
  outline.Add(gp_Pnt(kTouchX, kTouchY, kUnder));
  outline.Add(gp_Pnt(-kTouchX, kTouchY, kUnder));
  outline.Close();
  const TopoDS_Shape arm =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(0, 0, kTop - kUnder)).Shape();
  // (Its seam at x 10, between the two ends of the foot, near one of them.)
  const TopoDS_Shape boss =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, kCentre, ends.bottom), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), kBoss,
                               ends.top - ends.bottom)
          .Shape();
  ShapeUpgrade_UnifySameDomain one(BRepAlgoAPI_Fuse(arm, boss).Shape());
  one.Build();
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(one.Shape(), TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(one.Shape(), faces);
}

// The edges of the boss's foot on the underside, in one set.
std::vector<int> foot_of(const Shape& body) {
  std::vector<int> owner(static_cast<std::size_t>(body.edge_count()), -1);
  for (int e = 0; e < body.edge_count(); ++e) {
    if (BRep_Tool::Degenerated(body.edge(e))) {
      continue;
    }
    const BRepAdaptor_Curve curve(body.edge(e));
    bool on = true;
    for (const double share : {0.0, 0.5, 1.0}) {
      const gp_Pnt p =
          curve.Value(curve.FirstParameter() + share * (curve.LastParameter() - curve.FirstParameter()));
      on = on && std::abs(p.Z() - kUnder) < 1.0e-6 && std::abs(std::hypot(p.X(), p.Y() - kCentre) - kBoss) < 1.0e-6;
    }
    owner[static_cast<std::size_t>(e)] = on ? 0 : -1;
  }
  return owner;
}

FilletSet rounding_of(const Shape& body, const std::vector<int>& owner) {
  FilletSet set;
  set.radius = kBall;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (owner[static_cast<std::size_t>(e)] >= 0) {
      set.edges.push_back(body.edge_name(e));
    }
  }
  return set;
}

// Between the boss and the wall's plane past the arm's end, on one side of
// the arm (`way` 1 or -1), at the height `z`.
gp_Pnt in_sliver(double way, double z) {
  const double y = kTouchY + 1.2;
  const double x = 0.5 * (std::sqrt(kBoss * kBoss - (y - kCentre) * (y - kCentre)) +
                          kTouchX - 1.2 * std::tan(std::asin(1.0 / 15.0)));
  return gp_Pnt(way * x, y, z);
}

TopAbs_State state_of(const Shape& body, const gp_Pnt& p) {
  return BRepClass3d_SolidClassifier(body.occt(), p, 1.0e-6).State();
}

// The body rounded as it is to be: the walls end where the arm ends.
void check_ends(const Shape& body, const Shape& rounded, const Boss& ends) {
  CHECK(BRepCheck_Analyzer(rounded.occt()).IsValid());
  const double added = volume(rounded) - volume(body);
  std::printf("    %d faces, %.5f mm3 added (%.5f)\n", rounded.face_count(), added, kAdded);
  CHECK(std::abs(added - kAdded) < 0.01);
  // Under the underside continued, and in what was filled over it.
  for (const double way : {1.0, -1.0}) {
    CHECK(state_of(rounded, in_sliver(way, kUnder - 0.05)) == TopAbs_OUT);
    CHECK(state_of(rounded, in_sliver(way, kUnder + 0.1)) == TopAbs_OUT);
  }
  // No corner of the body past the arm's end between the boss's two ends.
  for (TopExp_Explorer v(rounded.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
    if (p.Z() > ends.bottom + 0.01 && p.Z() < ends.top - 0.01 && p.Y() > kTouchY + 1.0e-3) {
      std::printf("    a corner past the arm's end at (%.4f, %.4f, %.4f)\n", p.X(), p.Y(), p.Z());
      CHECK(false);
    }
  }
}

// The way past the narrow faces, each of its searches: without and with the
// walls past the far edges taken away, the foot's edges together and apart.
void test_way_past_the_underside() {
  const ShapePtr body = arm_with_boss(kLong);
  const std::vector<int> owner = foot_of(*body);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK(rounding_of(*body, owner).edges.size() == 2);
  const std::string generated = "F2:fillet(";
  int built = 0;
  int slivers = 0;
  for (int mode = 0; mode < 4; ++mode) {
    const bool walls = (mode & 1) != 0;
    const bool apart = mode >= 2;
    std::printf("  %s, %s:\n", walls ? "walls" : "no walls", apart ? "each edge apart" : "the edges together");
    std::optional<detail::Cutouts> cleared = detail::fill_overflow(*body, owner, kBall, 1.0, walls, apart);
    if (!cleared) {
      std::puts("    nothing filled");
      continue;
    }
    // (The points told wherever the sliver was filled.)
    const bool right = state_of(*cleared->body, in_sliver(1.0, kUnder + 0.1)) == TopAbs_IN;
    const bool left = state_of(*cleared->body, in_sliver(-1.0, kUnder + 0.1)) == TopAbs_IN;
    std::printf("    the sliver filled: +x %s, -x %s; %d points; past pointed ends: %s\n", right ? "yes" : "no",
                left ? "yes" : "no", static_cast<int>(cleared->open_space.size()),
                cleared->past_pointed_ends ? "yes" : "no");
    std::fflush(stdout);
    if (right || left) {
      ++slivers;
      CHECK(!cleared->open_space.empty());
    }
    ShapePtr rounded;
    try {
      rounded = fillet("F2", *cleared->body, std::vector<FilletSet>{rounding_of(*cleared->body, cleared->owner)});
    } catch (const std::exception& error) {
      std::printf("    not rounded: %s\n", error.what());
      continue;
    }
    if (!rounded || !detail::put_walls_back(*cleared, *rounded, generated, *body)) {
      std::puts("    the walls not put back");
      continue;
    }
    const ShapePtr result = detail::cut_out_again(rounded, *cleared, *body);
    if (!result) {
      std::puts("    refused");
      continue;
    }
    ++built;
    check_ends(*body, *result, kLong);
  }
  // (Refusing every one would hide what is cut out again.)
  CHECK(built > 0);
  // (Nor would searches that never fill the sliver show anything of it.)
  CHECK(slivers > 0);
}

// Whether the kernel's own rounding of the foot is valid: only told, as it
// changes with the kernel.
const char* direct_rounding(const Shape& body) {
  try {
    OCC_CATCH_SIGNALS
    // (On a copy: the rounding writes into the edges of its input.)
    const Shape own(BRepBuilderAPI_Copy(body.occt()).Shape());
    const std::vector<int> owner = foot_of(own);
    BRepFilletAPI_MakeFillet direct(own.occt());
    for (int e = 0; e < own.edge_count(); ++e) {
      if (owner[static_cast<std::size_t>(e)] >= 0) {
        direct.Add(kBall, own.edge(e));
      }
    }
    direct.Build();
    if (!direct.IsDone()) {
      return "not built";
    }
    return BRepCheck_Analyzer(direct.Shape()).IsValid() ? "valid" : "not valid";
  } catch (const Standard_Failure&) {
    return "failed";
  }
}

// The fillet itself, whichever way it goes: that shape, or refused in words.
void fillet_of_the_foot(const Boss& ends) {
  const ShapePtr body = arm_with_boss(ends);
  std::printf("  the boss from z %.0f to %.0f:\n", ends.bottom, ends.top);
  std::printf("    the kernel's own rounding: %s\n", direct_rounding(*body));
  std::fflush(stdout);
  ShapePtr rounded;
  try {
    rounded = fillet("F2", *body, std::vector<FilletSet>{rounding_of(*body, foot_of(*body))});
  } catch (const std::exception& error) {
    std::printf("    refused: %s\n", error.what());
    CHECK(!std::string(error.what()).empty());
    return;
  }
  CHECK(rounded != nullptr);
  if (rounded) {
    check_ends(*body, *rounded, ends);
  }
}

void test_fillet_of_the_foot() { fillet_of_the_foot(kLong); }

void test_fillet_of_the_short_boss() { fillet_of_the_foot(kShort); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_foot_past_arm_end) {
  test::guarded("the way past the underside", test::test_way_past_the_underside);
  test::guarded("the fillet of the foot", test::test_fillet_of_the_foot);
  test::guarded("the fillet of the short boss's foot", test::test_fillet_of_the_short_boss);
  if (test::failures == 0) {
    std::puts("test_fillet_foot_past_arm_end: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
