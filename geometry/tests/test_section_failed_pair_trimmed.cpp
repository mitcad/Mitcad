// SPDX-License-Identifier: MIT
// A failed pair of a plane and a face that ends short of it (mitcad#6330).
//
// A section is refused when OCCT could not intersect its plane with a face
// the plane crosses (mitcad#6115, test_section_failed_pair.cpp). Whether it
// crosses was told from OCCT's optimal box of the face, which is the box of
// the face's surface where the face fills only a part of it: a plane beyond
// the face but within its surface's box counted as crossing, and a section
// that lacked nothing was refused.
//
// Here the face is a triangle in the corner of the bowl z = x^2 + y^2 over
// the unit square, its corners at (0, 0), (0.5, 0) and (0, 0.5): the face
// reaches z = 0.25, its surface z = 2. Flagged as its surface's natural
// restriction, OCCT boxes the whole surface (test_trimmed_box.cpp).

#include <cstddef>
#include <cstdio>
#include <exception>
#include <vector>

#include <BOPAlgo_Alerts.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepLib.hxx>
#include <BRep_Builder.hxx>
#include <Geom2d_Line.hxx>
#include <GeomAbs_Shape.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_Surface.hxx>
#include <Message_Report.hxx>
#include <NCollection_Array2.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>

#include "../analysis/src/failed_pairs.hpp"
#include "bundled_test.hpp"
#include "mitcad/analysis/common.hpp"

namespace {

using mitcad::analysis::detail::crossing_lost;
using mitcad::analysis::detail::failed_face_pairs;

int failures = 0;

void check(bool ok, const char* expression, int line) {
  if (!ok) {
    std::fprintf(stderr, "test_section_failed_pair_trimmed.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The triangle in the corner of the bowl.
TopoDS_Face corner_of_bowl() {
  const double a[3] = {0.0, 0.0, 1.0}; // t^2 in Bernstein coefficients
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, 3);
  for (int i = 0; i < 3; ++i) {
    for (int j = 0; j < 3; ++j) {
      poles.SetValue(i + 1, j + 1, gp_Pnt(0.5 * i, 0.5 * j, a[i] + a[j]));
    }
  }
  const occ::handle<Geom_Surface> bowl = new Geom_BezierSurface(poles);
  const std::vector<gp_Pnt2d> corners = {gp_Pnt2d(0, 0), gp_Pnt2d(0.5, 0), gp_Pnt2d(0, 0.5)};
  BRepBuilderAPI_MakeWire wire;
  for (std::size_t k = 0; k < corners.size(); ++k) {
    const gp_Pnt2d& from = corners[k];
    const gp_Pnt2d& to = corners[(k + 1) % corners.size()];
    const occ::handle<Geom2d_Line> line = new Geom2d_Line(from, gp_Dir2d(to.XY() - from.XY()));
    wire.Add(BRepBuilderAPI_MakeEdge(line, bowl, 0.0, from.Distance(to)).Edge());
  }
  TopoDS_Face face = BRepBuilderAPI_MakeFace(bowl, wire.Wire(), true).Face();
  BRepLib::BuildCurves3d(face, 1.0e-7, GeomAbs_C1, 14, 0);
  BRep_Builder().NaturalRestriction(face, true);
  return face;
}

// A boolean's report that warns of the failed intersection of two shapes.
occ::handle<Message_Report> failed_pair(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  TopoDS_Compound pair;
  const BRep_Builder builder;
  builder.MakeCompound(pair);
  builder.Add(pair, a);
  builder.Add(pair, b);
  const occ::handle<Message_Report> report = new Message_Report;
  report->AddAlert(Message_Warning, new BOPAlgo_AlertIntersectionOfPairOfShapesFailed(pair));
  return report;
}

// The bounded piece of the plane at height z.
TopoDS_Face piece(double z) {
  return BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0, 0, z), gp_Dir(0, 0, 1)), -50.0, 50.0, -50.0, 50.0).Face();
}

void test_beyond_the_face() {
  const TopoDS_Face face = corner_of_bowl();
  // The control: OCCT's box of the face holds the plane at 0.6.
  CHECK(mitcad::analysis::bounds(face).max.z > 1.0);
  // Beyond the face, within its surface: nothing is lost.
  CHECK(!crossing_lost(failed_pair(piece(0.6), face)));
  CHECK(!crossing_lost(failed_pair(face, piece(0.6))));
  // The whole plane, as a section's curves take it.
  const TopoDS_Face whole = BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0, 0, 0.6), gp_Dir(0, 0, 1))).Face();
  CHECK(!crossing_lost(failed_pair(face, whole)));
  // At the face's top corners, and a hundredth past them and before them.
  CHECK(!crossing_lost(failed_pair(piece(0.25), face)));
  CHECK(!crossing_lost(failed_pair(piece(0.26), face)));
  CHECK(crossing_lost(failed_pair(piece(0.24), face)));
  // Across the face: its curve is lost.
  CHECK(crossing_lost(failed_pair(piece(0.1), face)));
  CHECK(crossing_lost(failed_pair(face, piece(0.1))));

  // Both turned and moved together: the same answers.
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(3, -2, 1), gp_Dir(1, 2, 3)), 0.7);
  const TopLoc_Location place(turn);
  CHECK(!crossing_lost(failed_pair(piece(0.6).Moved(place), face.Moved(place))));
  CHECK(crossing_lost(failed_pair(piece(0.1).Moved(place), face.Moved(place))));
}

void test_pairs() {
  const TopoDS_Face face = corner_of_bowl();
  const TopoDS_Face flat = piece(0.6);
  const auto pairs = failed_face_pairs(failed_pair(flat, face));
  CHECK(pairs.size() == 1);
  if (pairs.size() == 1) {
    CHECK(pairs[0].first.IsSame(flat) && pairs[0].second.IsSame(face));
  }
  CHECK(failed_face_pairs(occ::handle<Message_Report>()).empty());
}

} // namespace

MITCAD_BUNDLED_TEST(section_failed_pair_trimmed) {
  try {
    test_beyond_the_face();
    test_pairs();
  } catch (const std::exception& error) {
    std::fprintf(stderr, "unexpected exception: %s\n", error.what());
    return 1;
  }
  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("ok\n");
  return 0;
}
