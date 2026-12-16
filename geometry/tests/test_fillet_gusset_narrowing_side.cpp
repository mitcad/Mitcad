// SPDX-License-Identifier: MIT
// A gusset's wall-foot rounding and its chamfer's rounding over a side that
// narrows until their contacts meet (port patch 5016, mitcad#5016).
//
// A gusset 6 x 4 x 30 stands on a floor against a wall (the plane x = 0);
// its long edge is chamfered by the plane 60 x - 7.5 y + 9.5 z = 270, so
// its side y = 4 narrows from 5 at the floor to 0.25 at its top, a triangle
// of the wall, the side and the chamfer. The wall's edge with the side
// (concave) and the chamfer's edge with the side (convex) are rounded with
// 1 in one fillet, as the gussets of the design of mitcad#4981 (its
// Fillet20). Their contacts on the side cross at about z = 18, far below
// the side's top edge that joins their ends: OCCT's fillet now reports the
// two as overlapping, and MitCad's fillet rounds the chamfer's edge first
// (its blend cut by the wall where its contact reaches the wall's edge,
// about z = 24.4, and by the top) and the wall's edge on that result, its
// ball rolling on from the side onto the chamfer's rounding where the side
// runs out (the `.f3d` file's body has that shape). The result is valid,
// every face named, and its volume that of the two roundings made one after
// the other with OCCT's fillet alone. The same with the two edges in two
// sets of the fillet and in one, and with the whole body mirrored in y
// (mitcad#5058: the chamfer's rounding then runs from the gusset's top down
// and starts where the side is already narrower than its contact strip).

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <GProp_GProps.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRound = 1.0;

// 1, or -1 for the whole body mirrored in y (the gusset's side y = -4, the
// floor and the wall from y = -10 to 5; mitcad#5058: the chamfer's rounding
// then has its spine from the gusset's top down).
double g_side = 1.0;

// Where point p lies from the chamfer's plane 60 x - 7.5 y + 9.5 z = 270
// (along its normal; mirrored, 60 x + 7.5 y + 9.5 z = 270).
double from_chamfer(const gp_Pnt& p) {
  return (60 * p.X() - 7.5 * g_side * p.Y() + 9.5 * p.Z() - 270) / std::sqrt(60 * 60 + 7.5 * 7.5 + 9.5 * 9.5);
}

// The floor, the wall and the chamfered gusset, as one body.
ShapePtr gusset_body() {
  const double y0 = g_side > 0 ? -5.0 : -10.0;
  const TopoDS_Shape floor = BRepPrimAPI_MakeBox(gp_Pnt(-5, y0, -3), gp_Pnt(15, y0 + 15, 0)).Shape();
  const TopoDS_Shape wall = BRepPrimAPI_MakeBox(gp_Pnt(-5, y0, 0), gp_Pnt(0, y0 + 15, 40)).Shape();
  const double yb = g_side > 0 ? 0.0 : -4.0;
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0, yb, 0), gp_Pnt(6, yb + 4, 30)).Shape();
  const TopoDS_Face plane =
      BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(4.5, 0, 0), gp_Dir(60, -7.5 * g_side, 9.5)), -200, 200, -200, 200).Face();
  const TopoDS_Shape cut = BRepPrimAPI_MakeHalfSpace(plane, gp_Pnt(20, 20 * g_side, 20)).Solid();
  const TopoDS_Shape gusset = BRepAlgoAPI_Cut(block, cut).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Fuse(BRepAlgoAPI_Fuse(floor, wall).Shape(), gusset).Shape());
  unify.Build();
  return import_body(unify.Shape(), "F1", 0);
}

// The edges of the body whose middle point passes the test.
template <class F>
std::vector<int> edges_where(const Shape& body, F&& want) {
  std::vector<int> out;
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve c(TopoDS::Edge(body.edge(e)));
    if (want(c.Value(0.5 * (c.FirstParameter() + c.LastParameter())))) {
      out.push_back(e);
    }
  }
  return out;
}

// The wall's edge with the gusset's side (its middle below z_max).
std::vector<int> wall_edge(const Shape& body, double z_max) {
  return edges_where(body, [z_max](const gp_Pnt& p) {
    return std::abs(p.X()) < 1e-7 && std::abs(p.Y() - 4 * g_side) < 1e-7 && p.Z() > 0.5 && p.Z() < z_max;
  });
}

// The chamfer's edge with the side.
std::vector<int> chamfer_edge(const Shape& body) {
  return edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - 4 * g_side) < 1e-7 && p.X() > 0.1 && p.Z() > 0.5 && p.Z() < 29.5 &&
           std::abs(from_chamfer(p)) < 1e-6;
  });
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// OCCT's fillet alone of one edge of `shape`; a null shape when it fails.
TopoDS_Shape occt_rounded(const TopoDS_Shape& shape, const TopoDS_Shape& edge) {
  BRepFilletAPI_MakeFillet round(shape);
  round.Add(kRound, TopoDS::Edge(edge));
  try {
    OCC_CATCH_SIGNALS
    round.Build();
  } catch (const Standard_Failure& failure) {
    std::printf("  OCCT: %s\n", failure.what());
    return TopoDS_Shape();
  }
  return round.IsDone() ? round.Shape() : TopoDS_Shape();
}

void test_gusset(bool one_set) {
  std::printf("gusset%s, the two edges in %s\n", g_side > 0 ? "" : " mirrored", one_set ? "one set" : "two sets");
  const ShapePtr body = gusset_body();
  const std::vector<int> concave = wall_edge(*body, 29.5), convex = chamfer_edge(*body);
  CHECK(concave.size() == 1);
  CHECK(convex.size() == 1);
  if (concave.size() != 1 || convex.size() != 1) {
    return;
  }

  // OCCT's fillet alone, the chamfer's edge first and the wall's on that
  // result (found again there by its middle point).
  const ShapePtr copy = import_body(BRepBuilderAPI_Copy(body->occt()).Shape(), "F9", 0);
  const std::vector<int> copy_convex = chamfer_edge(*copy);
  CHECK(copy_convex.size() == 1);
  if (copy_convex.size() != 1) {
    return;
  }
  const TopoDS_Shape first = occt_rounded(copy->occt(), copy->edge(copy_convex.front()));
  CHECK(!first.IsNull() && BRepCheck_Analyzer(first).IsValid());
  if (first.IsNull()) {
    return;
  }
  const ShapePtr rounded_chamfer = import_body(first, "F8", 0);
  const std::vector<int> later = wall_edge(*rounded_chamfer, 20.0);
  CHECK(later.size() == 1);
  if (later.size() != 1) {
    return;
  }
  const TopoDS_Shape second = occt_rounded(rounded_chamfer->occt(), rounded_chamfer->edge(later.front()));
  CHECK(!second.IsNull() && BRepCheck_Analyzer(second).IsValid());
  if (second.IsNull()) {
    return;
  }
  const double expected = volume_of(second);

  // MitCad's fillet.
  std::vector<FilletSet> sets;
  if (one_set) {
    FilletSet set;
    set.edges = {body->edge_name(concave.front()), body->edge_name(convex.front())};
    set.radius = kRound;
    sets.push_back(set);
  } else {
    FilletSet wall_set, chamfer_set;
    wall_set.edges = {body->edge_name(concave.front())};
    wall_set.radius = kRound;
    chamfer_set.edges = {body->edge_name(convex.front())};
    chamfer_set.radius = kRound;
    sets = {wall_set, chamfer_set};
  }
  ShapePtr result;
  try {
    result = fillet("F3", *body, sets);
  } catch (const std::exception& failure) {
    std::printf("  MitCad: %s\n", failure.what());
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(result->notes().empty());
  for (int f = 0; f < result->face_count(); ++f) {
    CHECK(!result->face_names(f).empty());
  }
  std::printf("  %d faces, volume %.4f (one after the other: %.4f)\n", result->face_count(),
              volume_of(result->occt()), expected);
  CHECK(result->face_count() == body->face_count() + 3);
  CHECK_NEAR(volume_of(result->occt()), expected);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_gusset_narrowing_side) {
  try {
    for (const double side : {1.0, -1.0}) {
      test::g_side = side;
      for (const bool one_set : {true, false}) {
        test::test_gusset(one_set);
      }
    }
  } catch (const Standard_Failure& e) {
    std::fprintf(stderr, "unexpected OCCT error: %s\n", e.what());
    ++test::failures;
  }
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("test_fillet_gusset_narrowing_side: all checks passed\n");
  return 0;
}
