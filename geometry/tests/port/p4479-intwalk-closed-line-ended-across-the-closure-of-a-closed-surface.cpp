// SPDX-License-Identifier: MIT
// Port patch 4479: Defeaturing takes away a rounding between faces that are
// all B-spline surfaces (mitcad#4479, a follow-up of mitcad#4457): a body
// stored with every face and edge as B-splines, as some files store it.
// The grown side (closed but not periodic round the outline) and the grown
// top meet in a closed section that the walk starts where the side's seam
// crosses the top; the patch ends that line at the far end of the side's
// range instead of at its start's parameter, which made the section's
// tolerance as large as the body and the section dropped.
//
// With OCCT alone: p2971's closed C2 cubic spline (through eight points, a
// convex outline) extruded 25 up, its top rim rounded with 3, four pins of
// radius 3 and height 10 on the top at (+-30, +-12), and then every face and
// edge converted (BRepBuilderAPI_NurbsConvert: the top and the bottom planar
// B-spline patches, the side a B-spline surface linear up, the pins' sides
// and tops B-splines too). The rounding removed (BRepAlgoAPI_Defeaturing):
// valid, eleven faces, the side grown back up to the top; the side then
// drafted 3 degrees outward about the bottom (patch 4457) and the top rim
// rounded again with 3: each valid. Without the patch the removal leaves
// the body as it was (twelve faces, the rounding among them).

#include <chrono>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_HArray1.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHeight = 25.0;

// Prints the seconds since the last call (or since it was made): the test took
// 17 to 40 s instead of 3 while patch 6899 looked at a section with the square
// of its points (mitcad#7507).
class StepClock {
public:
  void step(const char* what) {
    const std::chrono::steady_clock::time_point now = std::chrono::steady_clock::now();
    std::printf("%s: %.2f s\n", what, std::chrono::duration<double>(now - last_).count());
    last_ = now;
  }

private:
  std::chrono::steady_clock::time_point last_ = std::chrono::steady_clock::now();
};

// p2971's outline: the closed C2 cubic spline through the eight points,
// parameterised by chord length, as a planar face.
TopoDS_Face outline() {
  const double xy[8][2] = {{60, 0}, {42, 30}, {0, 40}, {-42, 30}, {-60, 0}, {-42, -28}, {0, -35}, {42, -28}};
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, 8);
  occ::handle<NCollection_HArray1<double>> params = new NCollection_HArray1<double>(1, 9);
  double along = 0.0;
  for (int i = 0; i < 8; ++i) {
    points->SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], 0.0));
    if (i > 0) {
      along += points->Value(i + 1).Distance(points->Value(i));
    }
    params->SetValue(i + 1, along);
  }
  params->SetValue(9, along + points->Value(8).Distance(points->Value(1)));
  GeomAPI_Interpolate interpolate(points, params, true, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(interpolate.Curve());
  return BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
}

// The bounding box of a face: {x0, y0, z0, x1, y1, z1}.
std::vector<double> box_of(const TopoDS_Shape& face) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(face, box, false, false);
  std::vector<double> b(6, 0.0);
  box.Get(b[0], b[1], b[2], b[3], b[4], b[5]);
  return b;
}

// The face that runs from the bottom (z = 0) to `top`, wider than 50: the
// side.
TopoDS_Face side_of(const TopoDS_Shape& shape, double top) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const std::vector<double> b = box_of(f.Current());
    if (std::abs(b[2]) < 0.5 && std::abs(b[5] - top) < 0.5 && b[3] - b[0] > 50.0) {
      return TopoDS::Face(f.Current());
    }
  }
  return TopoDS_Face();
}

// The faces between z 20 and 25 wider than 50: the rounding of the rim.
std::vector<TopoDS_Face> roundings_of(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Face> faces;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const std::vector<double> b = box_of(f.Current());
    if (b[2] > 20.0 && b[5] < kHeight + 0.5 && b[3] - b[0] > 50.0 && std::abs(b[5] - b[2]) > 1.0) {
      faces.push_back(TopoDS::Face(f.Current()));
    }
  }
  return faces;
}

// The rounded prism with its four pins, every face and edge converted to
// B-splines.
TopoDS_Shape converted_rounded_prism() {
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(outline(), gp_Vec(0, 0, kHeight));
  const std::vector<TopoDS_Edge> rim =
      port::edges_where(prism, [](const gp_Pnt& p) { return std::abs(p.Z() - kHeight) < 1e-6; });
  CHECK(rim.size() == 1);
  TopoDS_Shape body = port::rounded(prism, rim, 3.0);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return body;
  }
  for (const double x : {30.0, -30.0}) {
    for (const double y : {12.0, -12.0}) {
      const TopoDS_Shape pin = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, kHeight), gp::DZ()), 3.0, 10.0).Shape();
      BRepAlgoAPI_Fuse fuse(body, pin);
      fuse.SimplifyResult();
      CHECK(fuse.IsDone());
      body = fuse.Shape();
    }
  }
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 12);
  return BRepBuilderAPI_NurbsConvert(body, true).Shape();
}

void test_rounding_between_bspline_faces_taken_away() {
  StepClock steps;
  const TopoDS_Shape body = converted_rounded_prism();
  CHECK(port::valid(body));
  steps.step("the body made");
  if (body.IsNull()) {
    return;
  }
  // Every face a B-spline surface.
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    CHECK(BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == GeomAbs_BSplineSurface);
  }
  const std::vector<TopoDS_Face> rounding = roundings_of(body);
  CHECK(rounding.size() == 1);
  if (rounding.size() != 1) {
    return;
  }
  BRepAlgoAPI_Defeaturing remover;
  remover.SetShape(body);
  remover.AddFaceToRemove(rounding.front());
  remover.SetRunParallel(false);
  remover.Build();
  steps.step("the rounding's removal");
  const bool done = remover.IsDone() && !remover.HasErrors() && !remover.HasWarnings();
  const TopoDS_Shape sharp = done ? remover.Shape() : TopoDS_Shape();
  std::printf("the rounding taken away: done %d, valid %d, faces %d\n", done ? 1 : 0, port::valid(sharp) ? 1 : 0,
              sharp.IsNull() ? 0 : port::count_of(sharp, TopAbs_FACE));
  CHECK(done);
  CHECK(port::valid(sharp));
  if (sharp.IsNull()) {
    return;
  }
  CHECK(port::count_of(sharp, TopAbs_SOLID) == 1);
  CHECK(port::count_of(sharp, TopAbs_FACE) == 11);
  CHECK(roundings_of(sharp).empty());
  // The side grown back up to the top.
  const TopoDS_Face side = side_of(sharp, kHeight);
  CHECK(!side.IsNull());
  if (side.IsNull()) {
    return;
  }
  steps.step("the removal's result looked at");
  // Drafted 3 degrees outward about the bottom (patch 4457), its top rim
  // rounded again with 3.
  TopoDS_Shape drafted;
  try {
    OCC_CATCH_SIGNALS
    BRepOffsetAPI_DraftAngle draft(sharp);
    draft.Add(side, gp::DZ(), -3.0 * test::kPi / 180.0, gp_Pln(gp::Origin(), gp::DZ()));
    CHECK(draft.AddDone());
    if (draft.AddDone()) {
      draft.Build();
      if (draft.IsDone()) {
        drafted = draft.Shape();
      }
    }
  } catch (const Standard_Failure& failure) {
    std::printf("draft: %s\n", failure.what());
  }
  steps.step("the draft");
  std::printf("drafted outward: valid %d, volume %.6g (before %.6g)\n", port::valid(drafted) ? 1 : 0,
              drafted.IsNull() ? 0.0 : port::volume_of(drafted), port::volume_of(sharp));
  CHECK(port::valid(drafted));
  if (drafted.IsNull()) {
    return;
  }
  CHECK(port::count_of(drafted, TopAbs_FACE) == 11);
  // Outward from the bottom up: more than the upright body.
  CHECK(port::volume_of(drafted) > port::volume_of(sharp));
  // The top rim: the long edge at the top's height (the pins' foot circles
  // are shorter than 20 across). Each edge once: an explorer meets a shared
  // edge once per face it bounds.
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(drafted, TopAbs_EDGE, edges);
  std::vector<TopoDS_Edge> new_rim;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const std::vector<double> b = box_of(edges(i));
    if (std::abs(b[2] - kHeight) < 1e-2 && std::abs(b[5] - kHeight) < 1e-2 && b[3] - b[0] > 100.0) {
      new_rim.push_back(TopoDS::Edge(edges(i)));
    }
  }
  CHECK(new_rim.size() == 1);
  steps.step("the draft's result looked at");
  const TopoDS_Shape again = port::rounded(drafted, new_rim, 3.0);
  steps.step("the rim rounded again");
  std::printf("the drafted rim rounded again: valid %d, faces %d\n", port::valid(again) ? 1 : 0,
              again.IsNull() ? 0 : port::count_of(again, TopAbs_FACE));
  CHECK(port::valid(again));
  CHECK(!again.IsNull() && port::count_of(again, TopAbs_FACE) == 12);
}

MITCAD_PORT_TEST("4479", test_rounding_between_bspline_faces_taken_away);

} // namespace
