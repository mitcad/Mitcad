// SPDX-License-Identifier: MIT
// Port patch 3080: the draft's vertex placement (mitcad#3080).
//
// 1. A cone frustum (radius 25 at z = 0, 10 at z = 50) joined with a boss of
//    radius 1.2, 2.4 high, standing on its top with its side 1e-5 past the
//    top rim; the cone's side drafted 3 degrees about z = 0. The draft widens
//    the top to radius 22.38: the rim's new circle and the boss's cylinder,
//    both about vertical axes, no longer meet where the boss crossed the rim,
//    and Extrema_ExtCS gives their distance but no points. Without the patch
//    the draft read an empty sequence there (SIGSEGV); with it the draft is
//    not done (the vertex cannot be placed), without a failure.
// 2. A closed spline through eight points extruded 2 up, a blind hole of
//    radius 0.145, 1 deep, cutting its side beside the spline's closing
//    point, the hole's faces taken away with Defeaturing (which leaves a
//    vertex on the top edge where the hole met it) and the side drafted
//    3 degrees inward about z = 0. The top edge's new curve is a closed,
//    not periodic B-spline from the seam; where the seam vertex's parameter
//    comes out short of its last one by more than PConfusion, the edge from
//    the seam left its curve and the body was invalid. With the patch it is
//    valid, of the volume of the same extrusion drafted without the hole
//    (Defeaturing grows the side back within 1e-4 of it).

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <NCollection_HArray1.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The face of the shape nearest to the point.
TopoDS_Face face_at(const TopoDS_Shape& shape, const gp_Pnt& point) {
  const TopoDS_Shape vertex = BRepBuilderAPI_MakeVertex(point);
  TopoDS_Face nearest;
  double best = 1e100;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    BRepExtrema_DistShapeShape distance(vertex, it.Current());
    if (distance.IsDone() && distance.Value() < best) {
      best = distance.Value();
      nearest = TopoDS::Face(it.Current());
    }
  }
  return nearest;
}

// The draft of one face 3 degrees about z = 0 with the pull direction +Z;
// `failed` is set where OCCT raised a failure (a signal it caught).
TopoDS_Shape drafted(const TopoDS_Shape& body, const TopoDS_Face& face, bool& failed) {
  failed = false;
  BRepOffsetAPI_DraftAngle draft(body);
  draft.Add(face, gp::DZ(), 3.0 * test::kPi / 180.0, gp_Pln(gp::Origin(), gp::DZ()));
  CHECK(draft.AddDone());
  try {
    OCC_CATCH_SIGNALS
    draft.Build();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "draft: %s\n", failure.what());
    failed = true;
    return TopoDS_Shape();
  }
  return draft.IsDone() ? draft.Shape() : TopoDS_Shape();
}

void test_boss_over_a_cone_rim_refused() {
  const TopoDS_Shape cone = BRepPrimAPI_MakeCone(25.0, 10.0, 50.0);
  const TopoDS_Shape boss = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(8.80001, 0, 50), gp::DZ()), 1.2, 2.4);
  BRepAlgoAPI_Fuse fuse(cone, boss);
  CHECK(fuse.IsDone());
  const TopoDS_Shape body = fuse.Shape();
  bool failed = false;
  const TopoDS_Shape result = drafted(body, face_at(body, gp_Pnt(17.5, 0, 25)), failed);
  CHECK(!failed);
  CHECK(result.IsNull());
}

void test_spline_side_closing_point() {
  const double xy[8][2] = {{2, 0},   {1.51, 1.14},    {0, 1.35},     {-1.51, 1.14},
                           {-2, 0},  {-1.31, -0.986}, {0, -1.65},    {1.31, -0.986}};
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
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true);
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(base, gp_Vec(0, 0, 2.0));

  bool failed = false;
  const TopoDS_Shape plain = drafted(prism, face_at(prism, gp_Pnt(-2, 0, 1)), failed);
  CHECK(port::valid(plain));

  const TopoDS_Shape hole = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(1.8549, 0, 1), gp::DZ()), 0.145, 1.5);
  BRepAlgoAPI_Cut cut(prism, hole);
  CHECK(cut.IsDone());
  const TopoDS_Shape holed = cut.Shape();
  BRepAlgoAPI_Defeaturing remover;
  remover.SetShape(holed);
  remover.AddFaceToRemove(face_at(holed, gp_Pnt(1.7099, 0, 1.5)));
  remover.AddFaceToRemove(face_at(holed, gp_Pnt(1.8549, 0, 1.0)));
  remover.SetRunParallel(false);
  remover.Build();
  CHECK(remover.IsDone() && !remover.HasErrors());
  if (!remover.IsDone()) {
    return;
  }
  const TopoDS_Shape result = drafted(remover.Shape(), face_at(remover.Shape(), gp_Pnt(-2, 0, 1)), failed);
  CHECK(!failed);
  CHECK(port::valid(result));
  if (port::valid(result) && port::valid(plain)) {
    CHECK_NEAR_TOL(port::volume_of(result), port::volume_of(plain), 1e-4);
    CHECK(port::count_of(result, TopAbs_FACE) == 3);
  }
}

} // namespace

MITCAD_PORT_TEST("3080", test_boss_over_a_cone_rim_refused);
MITCAD_PORT_TEST("3080", test_spline_side_closing_point);
