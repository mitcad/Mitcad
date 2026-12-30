// SPDX-License-Identifier: MIT
// detail::DistanceTo (measured_distance.hpp, mitcad#7190): a shape loaded
// once and measured from points, edges and faces in turn gives the distance
// and the nearest points a new BRepExtrema_DistShapeShape gives for each, to
// a solid (0 from a point inside it) and to a compound of its faces (not 0
// there), whatever was measured before; the same for a classifier loaded
// once and asked for one point after another; and a shape with nothing in it
// has no distance, as often as it is asked.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <optional>
#include <vector>

#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Extrema_ExtFlag.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "../src/measured_distance.hpp"
#include "bundled_test.hpp"
#include "check.hpp"

namespace test {
namespace {

using mitcad::geometry::detail::DistanceTo;

TopoDS_Compound faces_of(const TopoDS_Shape& shape) {
  BRep_Builder builder;
  TopoDS_Compound faces;
  builder.MakeCompound(faces);
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    builder.Add(faces, it.Current());
  }
  return faces;
}

// Points inside the cylinder, on it, and out of it on every side.
std::vector<gp_Pnt> points() {
  return {gp_Pnt(0, 0, 5),   gp_Pnt(30, 0, 5), gp_Pnt(3, 2, 9),   gp_Pnt(10, 0, 5),
          gp_Pnt(0, 0, -20), gp_Pnt(9, 9, 40), gp_Pnt(0, 12, 20), gp_Pnt(-4, 1, 1)};
}

// A box beside the cylinder, a ball above it and one crossing its side: every
// edge and face of them, and the points between them.
std::vector<TopoDS_Shape> measured_from() {
  std::vector<TopoDS_Shape> out;
  const std::vector<TopoDS_Shape> solids = {
      BRepPrimAPI_MakeBox(gp_Pnt(15, -3, 2), 4.0, 5.0, 6.0).Shape(),
      BRepPrimAPI_MakeSphere(gp_Pnt(1, 2, 35), 5.0).Shape(),
      BRepPrimAPI_MakeSphere(gp_Pnt(10, 0, 10), 3.0).Shape(),
  };
  const std::vector<gp_Pnt> between = points();
  std::size_t next = 0;
  for (const TopoDS_Shape& solid : solids) {
    for (const TopAbs_ShapeEnum kind : {TopAbs_FACE, TopAbs_EDGE}) {
      for (TopExp_Explorer it(solid, kind); it.More(); it.Next()) {
        if (kind == TopAbs_EDGE && BRep_Tool::Degenerated(TopoDS::Edge(it.Current()))) {
          continue; // (A ball's pole.)
        }
        out.push_back(it.Current());
        out.push_back(BRepBuilderAPI_MakeVertex(between[next++ % between.size()]).Vertex());
      }
    }
  }
  return out;
}

void test_same_as_a_new_measurement() {
  const TopoDS_Shape cylinder =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 10.0, 20.0).Shape();
  const std::vector<TopoDS_Shape> from = measured_from();
  CHECK(from.size() > 20);
  for (const TopoDS_Shape& to : {cylinder, TopoDS_Shape(faces_of(cylinder))}) {
    for (const Extrema_ExtFlag flag : {Extrema_ExtFlag_MINMAX, Extrema_ExtFlag_MIN}) {
      DistanceTo loaded(to, flag);
      for (const TopoDS_Shape& what : from) {
        const BRepExtrema_DistShapeShape fresh(what, to, flag);
        const BRepExtrema_DistShapeShape& kept = loaded.measure(what);
        CHECK(fresh.IsDone() && kept.IsDone());
        CHECK(fresh.NbSolution() > 0);
        CHECK(kept.NbSolution() == fresh.NbSolution());
        if (!fresh.IsDone() || !kept.IsDone() || fresh.NbSolution() < 1 ||
            kept.NbSolution() != fresh.NbSolution()) {
          continue;
        }
        CHECK(std::abs(kept.Value() - fresh.Value()) <= 1.0e-12);
        CHECK(kept.InnerSolution() == fresh.InnerSolution());
        if (!fresh.InnerSolution()) {
          CHECK(kept.PointOnShape2(1).Distance(fresh.PointOnShape2(1)) <= 1.0e-12);
          CHECK(kept.SupportOnShape2(1).IsSame(fresh.SupportOnShape2(1)));
        }
      }
    }
  }
}

void test_known_distances() {
  const TopoDS_Shape cylinder =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 10.0, 20.0).Shape();
  DistanceTo to_solid(cylinder);
  DistanceTo to_faces(faces_of(cylinder));
  // Twice round, so that each follows every kind of the others.
  for (int round = 0; round < 2; ++round) {
    CHECK(std::abs(to_solid.distance(gp_Pnt(30, 0, 5)).value_or(-1.0) - 20.0) <= 1.0e-9);
    CHECK(std::abs(to_solid.distance(gp_Pnt(3, 0, 9)).value_or(-1.0)) <= 1.0e-9);
    CHECK(std::abs(to_faces.distance(gp_Pnt(3, 0, 9)).value_or(-1.0) - 7.0) <= 1.0e-9);
    CHECK(std::abs(to_faces.distance(gp_Pnt(0, 0, -20)).value_or(-1.0) - 20.0) <= 1.0e-9);
  }
}

void test_nothing_to_measure() {
  BRep_Builder builder;
  TopoDS_Compound empty;
  builder.MakeCompound(empty);
  DistanceTo to_empty(empty);
  CHECK(!to_empty.distance(gp_Pnt(1, 2, 3)));
  CHECK(!to_empty.distance(gp_Pnt(3, 2, 1)));
  DistanceTo to_null{TopoDS_Shape()};
  CHECK(!to_null.distance(gp_Pnt(1, 2, 3)));
}

void test_one_classifier() {
  const TopoDS_Shape cylinder =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 10.0, 20.0).Shape();
  BRepClass3d_SolidClassifier loaded(cylinder);
  for (const double tolerance : {1.0e-7, 1.0e-3}) {
    for (const gp_Pnt& point : points()) {
      loaded.Perform(point, tolerance);
      CHECK(loaded.State() == BRepClass3d_SolidClassifier(cylinder, point, tolerance).State());
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(measured_distance) {
  test::guarded("test_same_as_a_new_measurement", test::test_same_as_a_new_measurement);
  test::guarded("test_known_distances", test::test_known_distances);
  test::guarded("test_nothing_to_measure", test::test_nothing_to_measure);
  test::guarded("test_one_classifier", test::test_one_classifier);
  if (test::failures == 0) {
    std::puts("test_measured_distance: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
