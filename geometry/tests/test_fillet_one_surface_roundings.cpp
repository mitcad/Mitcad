// SPDX-License-Identifier: MIT
// Roundings of one fillet that lie on one surface and meet along an edge
// come out of Fillet as one face, as the bodies the files store have them
// (the join of faces on one surface after a fillet, mitcad#1261; the two
// readings of mitcad#4762's case, whose cause was the full round's middle
// line ending between two faces, test_join_full_round_middle.cpp).
//
// A wall 1 thick whose two top edges are rounded with 0.5: the top is used
// up (a full round), and the geometry kernel's fillet builds two quarter
// cylinders of one axis meeting along the top's middle line: one half
// cylinder named after both edges, and the volume the same.
//
// A block made of two halves fused, its faces joined but its edges kept in
// pieces: the front face meets the top in two edges that continue each
// other along one line, split at a vertex where no other edge meets them
// (as an imported design's edge comes in two pieces, `E{…}#0` and `#1`).
// The kernel's fillet of both pieces builds one rounding face per piece,
// two halves of one cylinder meeting along a cross-section at the vertex:
// one cylinder face, named after both pieces, and the volume the same.
//
// Where only one piece is rounded the rounding ends at the vertex and
// nothing is joined; where the pieces are rounded with two radii the two
// faces lie on two surfaces and stay apart.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <GProp_GProps.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kLength = 25.0; // the block's length (along x)
constexpr double kSplit  = 10.0; // where its halves meet
constexpr double kSide   = 10.0; // its depth and height

// The block of two halves, its faces joined, its edges in pieces.
ShapePtr block_in_pieces() {
  const TopoDS_Shape left = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(kSplit, kSide, kSide)).Shape();
  const TopoDS_Shape right = BRepPrimAPI_MakeBox(gp_Pnt(kSplit, 0, 0), gp_Pnt(kLength, kSide, kSide)).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Fuse(left, right).Shape(), false, true, false);
  unify.Build();
  return import_body(unify.Shape(), "F1", 0);
}

// The pieces of the edge between the front face (y = 0) and the top
// (z = kSide), in order along x.
std::vector<int> front_top_pieces(const Shape& body) {
  std::vector<int> out;
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve c(TopoDS::Edge(body.edge(e)));
    const gp_Pnt a = c.Value(c.FirstParameter()), b = c.Value(c.LastParameter());
    if (std::abs(a.Y()) < 1e-9 && std::abs(b.Y()) < 1e-9 && std::abs(a.Z() - kSide) < 1e-9 &&
        std::abs(b.Z() - kSide) < 1e-9) {
      out.push_back(e);
    }
  }
  std::sort(out.begin(), out.end(), [&](int i, int j) {
    const BRepAdaptor_Curve ci(TopoDS::Edge(body.edge(i))), cj(TopoDS::Edge(body.edge(j)));
    return ci.Value(0.5 * (ci.FirstParameter() + ci.LastParameter())).X() <
           cj.Value(0.5 * (cj.FirstParameter() + cj.LastParameter())).X();
  });
  return out;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The result's cylinder faces.
std::vector<int> cylinders(const Shape& result) {
  std::vector<int> out;
  for (int f = 0; f < result.face_count(); ++f) {
    if (BRepAdaptor_Surface(result.face(f)).GetType() == GeomAbs_Cylinder) {
      out.push_back(f);
    }
  }
  return out;
}

bool holds(const Shape& result, int face, const std::string& name) {
  const NameList& names = result.face_names(face);
  return std::find(names.begin(), names.end(), name) != names.end();
}

// Both pieces rounded with one radius: one rounding face.
void test_both_pieces() {
  std::printf("both pieces rounded with 2\n");
  const ShapePtr body = block_in_pieces();
  CHECK(body->face_count() == 6);
  const std::vector<int> pieces = front_top_pieces(*body);
  CHECK(pieces.size() == 2);
  if (pieces.size() != 2) {
    return;
  }
  FilletSet set;
  set.edges = {body->edge_name(pieces[0]), body->edge_name(pieces[1])};
  set.radius = 2.0;
  const ShapePtr result = fillet("F2", *body, {set});
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(result->face_count() == 7);
  const std::vector<int> round = cylinders(*result);
  CHECK(round.size() == 1);
  if (round.size() != 1) {
    return;
  }
  CHECK(holds(*result, round.front(), "F2:fillet(" + body->edge_name(pieces[0]) + ")"));
  CHECK(holds(*result, round.front(), "F2:fillet(" + body->edge_name(pieces[1]) + ")"));
  for (int f = 0; f < result->face_count(); ++f) {
    CHECK(!result->face_names(f).empty());
  }
  CHECK_NEAR(volume_of(result->occt()), kLength * kSide * kSide - (4.0 - kPi) * kLength);
}

// A wall 1 thick, its two top edges rounded with 0.5: one half cylinder.
void test_full_round() {
  std::printf("a wall's top rounded over its whole thickness\n");
  constexpr double kThick = 1.0, kHigh = 10.0, kRadius = 0.5;
  const ShapePtr body =
      import_body(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(kLength, kThick, kHigh)).Shape(), "F1", 0);
  std::vector<int> top;
  for (int e = 0; e < body->edge_count(); ++e) {
    const BRepAdaptor_Curve c(TopoDS::Edge(body->edge(e)));
    const gp_Pnt a = c.Value(c.FirstParameter()), b = c.Value(c.LastParameter());
    if (std::abs(a.Z() - kHigh) < 1e-9 && std::abs(b.Z() - kHigh) < 1e-9 && std::abs(a.X() - b.X()) > 1e-6) {
      top.push_back(e);
    }
  }
  CHECK(top.size() == 2);
  if (top.size() != 2) {
    return;
  }
  FilletSet set;
  set.edges = {body->edge_name(top[0]), body->edge_name(top[1])};
  set.radius = kRadius;
  ShapePtr result;
  try {
    result = fillet("F2", *body, {set});
  } catch (const std::exception& failure) {
    std::fprintf(stderr, "  the full round failed: %s\n", failure.what());
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  // (The two sides, the two ends, the bottom and the half cylinder.)
  CHECK(result->face_count() == 6);
  const std::vector<int> round = cylinders(*result);
  CHECK(round.size() == 1);
  if (round.size() != 1) {
    return;
  }
  CHECK(holds(*result, round.front(), "F2:fillet(" + body->edge_name(top[0]) + ")"));
  CHECK(holds(*result, round.front(), "F2:fillet(" + body->edge_name(top[1]) + ")"));
  for (int f = 0; f < result->face_count(); ++f) {
    CHECK(!result->face_names(f).empty());
  }
  CHECK_NEAR(volume_of(result->occt()),
             kLength * kThick * kHigh - 2.0 * (kRadius * kRadius - kPi * kRadius * kRadius / 4.0) * kLength);
}

// One piece rounded: the rounding ends at the vertex, nothing joined.
void test_one_piece() {
  std::printf("one piece rounded with 2\n");
  const ShapePtr body = block_in_pieces();
  const std::vector<int> pieces = front_top_pieces(*body);
  CHECK(pieces.size() == 2);
  if (pieces.size() != 2) {
    return;
  }
  FilletSet set;
  set.edges = {body->edge_name(pieces[1])};
  set.radius = 2.0;
  const ShapePtr result = fillet("F2", *body, {set});
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(cylinders(*result).size() == 1);
}

// The pieces rounded with two radii: two surfaces, two faces.
void test_two_radii() {
  std::printf("the pieces rounded with 2 and 3\n");
  const ShapePtr body = block_in_pieces();
  const std::vector<int> pieces = front_top_pieces(*body);
  CHECK(pieces.size() == 2);
  if (pieces.size() != 2) {
    return;
  }
  FilletSet first, second;
  first.edges = {body->edge_name(pieces[0])};
  first.radius = 2.0;
  second.edges = {body->edge_name(pieces[1])};
  second.radius = 3.0;
  ShapePtr result;
  try {
    result = fillet("F2", *body, {first, second});
  } catch (const std::exception& failure) {
    // (Two radii meeting at a smooth vertex: the kernel may refuse it; what
    // is checked is only that no join is made where it builds.)
    std::printf("  %s\n", failure.what());
    return;
  }
  for (const int f : cylinders(*result)) {
    CHECK(!(holds(*result, f, "F2:fillet(" + body->edge_name(pieces[0]) + ")") &&
            holds(*result, f, "F2:fillet(" + body->edge_name(pieces[1]) + ")")));
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_one_surface_roundings) {
  try {
    test::guarded("full round", test::test_full_round);
    test::guarded("both pieces", test::test_both_pieces);
    test::guarded("one piece", test::test_one_piece);
    test::guarded("two radii", test::test_two_radii);
  } catch (const Standard_Failure& e) {
    std::fprintf(stderr, "unexpected OCCT error: %s\n", e.what());
    ++test::failures;
  }
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("test_fillet_one_surface_roundings: all checks passed\n");
  return 0;
}
