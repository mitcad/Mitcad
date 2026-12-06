// SPDX-License-Identifier: MIT
// Port patch 3384 (mitcad#3384, a stress corpus item's Shell): where the
// image of an edge gives no edge of the offset face to intersect at a
// vertex, the offset is not done instead of taking a null edge as one.
//
// A 10 x 10 x 1 plate with a neck lofted on its top as MitCad's loft builds
// it: from a 0.4 x 0.4 square at z 1 to a circle of diameter 0.4 at z 1.4,
// tangent edges merged (four B-spline sides and a flat top). Offset 0.24
// inside with sharp joins, as MitCad's Shell calls it (tolerance 1e-6): the
// neck is thinner than twice the offset, its sides' offsets turn over, and
// the image of the neck's top edge on a side's offset came as three tiny
// pieces running there and back, with none to start a chain from. The null
// edge that then stood for it was taken as an edge, and the offset crashed
// (a segmentation fault in BRep_Tool::IsClosed). Expected: no crash and no
// exception; the offset not done, with BRepOffset_CannotExtentEdge.

#include <cstdio>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/shape.hpp"
#include "port_test.hpp"

namespace {

using namespace mitcad::geometry;

constexpr double kWall = 0.24;

// The neck: the square's region at z 1 lofted to the circle's at z 1.4,
// as the model's Loft of two sketch regions builds it.
TopoDS_Shape neck() {
  const std::vector<gp_Pnt2d> square = {gp_Pnt2d(-0.2, -0.2), gp_Pnt2d(0.2, -0.2), gp_Pnt2d(0.2, 0.2),
                                        gp_Pnt2d(-0.2, 0.2)};
  Region outline;
  Loop loop;
  std::string key = "r{";
  for (int i = 0; i < 4; ++i) {
    const auto curve = [](int k) { return "c" + std::to_string((k + 4) % 4 + 5); };
    Segment segment;
    segment.kind = SegmentKind::Line;
    segment.start = square[static_cast<std::size_t>(i)];
    segment.end = square[static_cast<std::size_t>((i + 1) % 4)];
    segment.name = curve(i) + "[" + curve(i - 1) + "," + curve(i + 1) + "]";
    key += (i == 0 ? "" : ",") + segment.name;
    loop.segments.push_back(segment);
  }
  outline.loops.push_back(loop);
  outline.name = key + "}";
  Region circle = circle_region(0.0, 0.0, 0.2);
  circle.loops[0].segments[0].name = "c2";
  circle.name = "r{c2}";
  LoftSpec spec;
  spec.feature = "F6";
  LoftSection bottom;
  LoftSection top;
  bottom.frame.origin = gp_Pnt(0.0, 0.0, 1.0);
  bottom.region = outline;
  top.frame.origin = gp_Pnt(0.0, 0.0, 1.4);
  top.region = circle;
  spec.sections = {bottom, top};
  // Tangent Edges: Merge, as a new loft from the panel or MCP takes it:
  // the circle's two arcs on either side of its start (on the side from
  // (0.2, -0.2) to (0.2, 0.2)) one edge, that side one face. Without it
  // that side is two faces and the offset goes another way.
  spec.merge_tangent = true;
  const ShapePtr lofted = loft(spec);
  return lofted ? lofted->occt() : TopoDS_Shape();
}

// The plate with the neck joined on, faces on one surface merged; null
// where the loft or the join fails.
TopoDS_Shape body() {
  const TopoDS_Shape lofted = neck();
  if (lofted.IsNull()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -5.0, 0.0), 10.0, 10.0, 1.0).Shape();
  BRepAlgoAPI_Fuse fuse(plate, lofted);
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape());
  unify.Build();
  return unify.Shape();
}

void test_neck_thinner_than_twice_the_wall_offset_inside() {
  const TopoDS_Shape shape = body();
  CHECK(!shape.IsNull());
  if (shape.IsNull()) {
    return;
  }
  CHECK(port::valid(shape));
  // The plate's six faces and the neck's four sides and top.
  std::printf("the body: %d faces\n", port::count_of(shape, TopAbs_FACE));
  CHECK(port::count_of(shape, TopAbs_FACE) == 11);
  BRepOffset_MakeOffset maker;
  bool raised = false;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(shape, -kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.MakeOffsetShape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the offset raised '%s'\n", failure.what());
    raised = true;
  }
  CHECK(!raised);
  if (raised) {
    return;
  }
  std::printf("the offset 0.24 inside: %s, error %d\n", maker.IsDone() ? "done" : "not done",
              static_cast<int>(maker.Error()));
  CHECK(!maker.IsDone());
  CHECK(maker.Error() == BRepOffset_CannotExtentEdge);
}

} // namespace

MITCAD_PORT_TEST("3384", test_neck_thinner_than_twice_the_wall_offset_inside);
