// SPDX-License-Identifier: MIT
// A cylinder, and a cylinder whose side is drafted 10 degrees (a cone),
// cut flat along the line of the side's seam from the top down to a step
// (mitcad#4417, GitHub mitcad/Mitcad#1512): MitCad's Cut, then the
// geometry kernel's rounding of the edge between the top and the cut face.
//
// The body: 30 across and 30 high about Z, the side's seam the line
// x = r(z), y = 0; the cut takes away y >= u0 above z = 8 (a box), leaving
// a flat face in y = u0 from the top rim down to a half-disc step.
//   - u0 = 0, the cut face through the seam: the cut kept the piece of the
//     seam line above the step, which the side uses once (it bounds the
//     side from one side only), with both of the seam's curves on the side.
//     The checker passed it, but the rounding took the piece for a seam,
//     and every radius gave an invalid solid (the end of the rounding cut
//     on the side a period away from the side's outline). MitCad's Cut now
//     gives such an edge the one curve of its use (boolean.cpp,
//     single_curve_seams): no edge of the result is closed on a face that
//     uses it once, and the rounding of 0.001, 1 and 3 mm is one valid
//     solid of the volume the geometry kernel gives (OCCT lab, mitcad#4417:
//     the same body with the extra curve taken away by hand).
//   - u0 = 0.5, the cut face beside the seam (the seam kept above the
//     step): as before, the same radii valid (the control).
// The bodies' volumes before the rounding are the exact ones (a frustum
// less half of its part above z = 8).

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <BRepBndLib.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"

namespace {

namespace g = mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

Bnd_Box box_of(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::Add(shape, box, false);
  return box;
}

// The cylinder of radius 15 and height 30, its side drafted `degrees`
// about the bottom, narrowing upward (0: as it is).
TopoDS_Shape drafted_cylinder(double degrees) {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(15.0, 30.0).Shape();
  if (degrees == 0.0) {
    return cylinder;
  }
  TopoDS_Face side;
  for (TopExp_Explorer it(cylinder, TopAbs_FACE); it.More(); it.Next()) {
    const Bnd_Box box = box_of(it.Current());
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z1 - z0 > 29.0) {
      side = TopoDS::Face(it.Current());
    }
  }
  // The draft's sign that narrows the side upward.
  for (const double sign : {1.0, -1.0}) {
    BRepOffsetAPI_DraftAngle draft(cylinder);
    draft.Add(side, gp_Dir(0.0, 0.0, 1.0), sign * degrees * kPi / 180.0, gp_Pln(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)));
    draft.Build();
    if (!draft.IsDone()) {
      continue;
    }
    if (volume_of(draft.Shape()) < volume_of(cylinder)) {
      return draft.Shape();
    }
  }
  CHECK(false);
  return cylinder;
}

// The exact volume of the body cut at y >= u0 above z = 8 for u0 = 0.
double exact_volume(double degrees) {
  const double t = std::tan(degrees * kPi / 180.0);
  const auto r = [t](double z) { return 15.0 - z * t; };
  const auto frustum = [&r](double z0, double z1) {
    return kPi * (z1 - z0) / 3.0 * (r(z0) * r(z0) + r(z0) * r(z1) + r(z1) * r(z1));
  };
  return frustum(0.0, 30.0) - frustum(8.0, 30.0) / 2.0;
}

// The edges of `shape` that a face uses once but stores two curves on.
int closed_edges_used_once(const TopoDS_Shape& shape) {
  int found = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current().Oriented(TopAbs_FORWARD));
    NCollection_DataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher> uses;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      int* seen = uses.ChangeSeek(e.Current());
      if (seen != nullptr) {
        ++*seen;
      } else {
        uses.Bind(e.Current(), 1);
      }
    }
    for (NCollection_DataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher>::Iterator it(uses); it.More(); it.Next()) {
      if (it.Value() == 1 && BRep_Tool::IsClosed(TopoDS::Edge(it.Key()), face)) {
        ++found;
      }
    }
  }
  return found;
}

// The edge of `shape` in the plane z = 30 and y = u0 (between the top and
// the cut face); null where there is not exactly one. Each edge is looked
// at once (an explorer over the solid meets an edge once per face using it).
TopoDS_Edge top_cut_edge(const TopoDS_Shape& shape, double u0) {
  TopoDS_Edge edge;
  int count = 0;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box_of(edges(i)).Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(z0 - 30.0) < 1e-3 && std::abs(z1 - 30.0) < 1e-3 && std::abs(y0 - u0) < 1e-3 &&
        std::abs(y1 - u0) < 1e-3 && x1 - x0 > 1.0) {
      edge = TopoDS::Edge(edges(i));
      ++count;
    }
  }
  if (count != 1) {
    std::printf("    edges between the top and the cut face: %d\n", count);
  }
  return count == 1 ? edge : TopoDS_Edge();
}

void check_cut_and_roundings(const char* what, double degrees, double u0, const double (&rounded)[3]) {
  std::printf("  %s\n", what);
  const g::Shape body(drafted_cylinder(degrees));
  const g::Shape tool(BRepPrimAPI_MakeBox(gp_Pnt(-40.0, u0, 8.0), gp_Pnt(40.0, u0 + 40.0, 48.0)).Shape());
  g::BooleanResult cut;
  try {
    cut = g::boolean(g::BooleanOp::Cut, {&body}, tool);
  } catch (const std::exception& error) {
    std::printf("  the cut refused: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return;
  }
  const TopoDS_Shape result = cut.pieces.front().shape->occt();
  CHECK(BRepCheck_Analyzer(result).IsValid());
  CHECK(closed_edges_used_once(result) == 0);
  if (u0 == 0.0) {
    const double exact = exact_volume(degrees);
    std::printf("    cut: %.6f mm3 (exact %.6f)\n", volume_of(result), exact);
    CHECK(std::abs(volume_of(result) - exact) < 1e-6 * exact);
  }
  const TopoDS_Edge edge = top_cut_edge(result, u0);
  CHECK(!edge.IsNull());
  if (edge.IsNull()) {
    return;
  }
  const double radii[3] = {0.001, 1.0, 3.0};
  for (int i = 0; i < 3; ++i) {
    try {
      BRepFilletAPI_MakeFillet fillet(result);
      fillet.Add(radii[i], edge);
      fillet.Build();
      CHECK(fillet.IsDone());
      if (!fillet.IsDone()) {
        continue;
      }
      const double volume = volume_of(fillet.Shape());
      const bool valid = BRepCheck_Analyzer(fillet.Shape()).IsValid();
      std::printf("    rounded %g: %s, %.6f mm3 (expected %.6f)\n", radii[i], valid ? "valid" : "NOT VALID", volume,
                  rounded[i]);
      CHECK(valid);
      CHECK(std::abs(volume - rounded[i]) < 1e-5 * rounded[i]);
    } catch (const Standard_Failure& failure) {
      std::printf("    rounded %g: the kernel failed: %s\n", radii[i], failure.what());
      CHECK(false);
    }
  }
  // The input bodies stay as they were.
  CHECK(BRepCheck_Analyzer(body.occt()).IsValid());
}

void test_drafted_cylinder_cut_along_its_seam() {
  check_cut_and_roundings("drafted 10 degrees, the cut face through the seam", 10.0, 0.0,
                          {9873.144377, 9868.961732, 9835.331663});
}

void test_cylinder_cut_along_its_seam() {
  check_cut_and_roundings("not drafted, the cut face through the seam", 0.0, 0.0,
                          {13430.308588, 13423.871961, 13372.466447});
}

void test_drafted_cylinder_cut_beside_its_seam() {
  check_cut_and_roundings("drafted 10 degrees, the cut face 0.5 beside the seam", 10.0, 0.5,
                          {10129.360251, 10125.177858, 10091.463096});
}

} // namespace

MITCAD_BUNDLED_TEST(cut_along_side_seam) {
  test::guarded("test_drafted_cylinder_cut_along_its_seam", test_drafted_cylinder_cut_along_its_seam);
  test::guarded("test_cylinder_cut_along_its_seam", test_cylinder_cut_along_its_seam);
  test::guarded("test_drafted_cylinder_cut_beside_its_seam", test_drafted_cylinder_cut_beside_its_seam);
  if (test::failures == 0) {
    std::puts("test_cut_along_side_seam: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
