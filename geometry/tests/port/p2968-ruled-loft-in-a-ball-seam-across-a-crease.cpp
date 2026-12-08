// SPDX-License-Identifier: MIT
// Port patch 2968 (mitcad#2968, the acid tests' acid-9 stage 5): where two
// offset faces meet along several edges (a crease split where a sphere's
// seam crosses it), the branch of their intersection found again with the
// second edge is added only where it does not run along the piece the pair
// has already.
//
// A ruled loft from a 40 x 40 square at z 0 to the same square turned 45
// degrees about z at z 100 (four twisted faces), cut by a ball of radius 55
// centred at (0, 0, 50), which trims its eight corners; the faces on the
// same surface merged. Offset 1 inside with sharp joins (the intersection),
// as the cavity of MitCad's Shell calls it (tolerance 1e-6). The ball's
// seam is turned about z: at 0 and 10 degrees it crosses the edge between a
// twisted face and the ball's patch at the top corner on +x, before not
// done (both pieces of the branch kept, overlapping, and neither offset
// face got a loop); at 20 degrees it crosses no edge, at -10 the other
// twisted face's edge (done before and now).
// Expected for every turn: done, one valid closed shell of 14 faces, the
// faces of the offset 1 from the body, and the same volume for every turn
// (the same body).
//
// The same patch, in the defeaturing (acid-9 stage 5: MitCad's Shell takes
// away the convex roundings no wider than the wall before the cavity's
// offset): the body with the eight corner patches' sixteen edges to the
// twisted faces rounded 1 mm, the roundings taken away at once. Each
// twisted face is beside four roundings; each rounding's gap was filled
// from an extension of its own, and the face came back in pieces on
// different surfaces (29 faces), its straight and round boundaries split
// where the gaps were, and the offset of that body was not done. Now the
// faces several roundings share are extended once, the pieces put back on
// the face's own surface (a piece on a trimmed sphere on its basis
// sphere), and the boundaries left in pieces on one line or circle made one
// edge each. Expected: valid, 14 faces and 37 edges as the body before the
// roundings, its volume, and its offset 1 inside done, valid, with the
// volume of the body's own offset.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kWall = 1.0;

// The ruled loft between the squares.
TopoDS_Shape tower() {
  const double h = 20.0 * std::sqrt(2.0);
  BRepBuilderAPI_MakePolygon bottom(gp_Pnt(20, 20, 0), gp_Pnt(-20, 20, 0), gp_Pnt(-20, -20, 0), gp_Pnt(20, -20, 0),
                                    true);
  BRepBuilderAPI_MakePolygon top(gp_Pnt(0, h, 100), gp_Pnt(-h, 0, 100), gp_Pnt(0, -h, 100), gp_Pnt(h, 0, 100), true);
  BRepOffsetAPI_ThruSections loft(true, true);
  loft.AddWire(bottom.Wire());
  loft.AddWire(top.Wire());
  loft.Build();
  return loft.IsDone() ? loft.Shape() : TopoDS_Shape();
}

// The loft cut by the ball, its seam turned `degrees` about z, faces on
// the same surface merged; null where the boolean fails.
TopoDS_Shape body(double degrees) {
  const TopoDS_Shape loft = tower();
  if (loft.IsNull()) {
    return TopoDS_Shape();
  }
  const double a = degrees * kPi / 180.0;
  const gp_Ax2 frame(gp_Pnt(0, 0, 50), gp_Dir(0, 0, 1), gp_Dir(std::cos(a), std::sin(a), 0));
  BRepAlgoAPI_Common common(loft, BRepPrimAPI_MakeSphere(frame, 55.0).Shape());
  if (!common.IsDone() || common.HasErrors()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(common.Shape());
  unify.Build();
  return unify.Shape();
}

// The body offset 1 inside, sharp joins; null where not done.
TopoDS_Shape offset_of(const char* label, const TopoDS_Shape& shape) {
  BRepOffset_MakeOffset maker;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(shape, -kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.MakeOffsetShape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the offset raised '%s'\n", label, failure.what());
    return TopoDS_Shape();
  }
  if (!maker.IsDone()) {
    std::fprintf(stderr, "%s: the offset not done: error %d\n", label, static_cast<int>(maker.Error()));
    return TopoDS_Shape();
  }
  return maker.Shape();
}

// The offset of the body with the ball's seam turned `degrees`, checked;
// its volume (0 where it failed).
double check_turned(double degrees) {
  char label[64];
  std::snprintf(label, sizeof label, "seam at %g degrees", degrees);
  const TopoDS_Shape shape = body(degrees);
  CHECK(!shape.IsNull());
  CHECK(port::valid(shape));
  if (shape.IsNull()) {
    return 0.0;
  }
  CHECK(port::count_of(shape, TopAbs_FACE) == 14);
  const TopoDS_Shape result = offset_of(label, shape);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return 0.0;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == 14);
  // Every face of the offset 1 from the body's faces.
  for (TopExp_Explorer faces(result, TopAbs_FACE); faces.More(); faces.Next()) {
    BRepExtrema_DistShapeShape distance(faces.Current(), shape);
    CHECK(distance.IsDone());
    if (!distance.IsDone()) {
      continue;
    }
    if (std::abs(distance.Value() - kWall) > 1e-4) {
      std::fprintf(stderr, "%s: a face of the offset %.6f mm from the body\n", label, distance.Value());
    }
    CHECK(std::abs(distance.Value() - kWall) <= 1e-4);
  }
  const double v = std::abs(port::volume_of(result));
  std::printf("%s: %.4f mm3\n", label, v);
  return v;
}

void test_ball_seam_across_a_crease_offset_inside() {
  const double crossing = check_turned(0.0);
  const double crossing_further = check_turned(10.0);
  const double clear = check_turned(20.0);
  const double other_side = check_turned(-10.0);
  CHECK(clear > 1.0e5);
  // The same body every time: the same volume (within 1e-5 of it).
  for (const double v : {crossing, crossing_further, other_side}) {
    CHECK(std::abs(v - clear) <= 1e-5 * clear);
  }
}

// The body with the edges between the ball's patches and the twisted faces
// rounded 1 mm, and the rounding faces; null where the rounding fails.
TopoDS_Shape rounded(const TopoDS_Shape& shape, NCollection_List<TopoDS_Shape>& roundings) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of);
  BRepFilletAPI_MakeFillet fillet(shape);
  int edges = 0;
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    if (faces_of(i).Extent() != 2) {
      continue;
    }
    const GeomAbs_SurfaceType a = BRepAdaptor_Surface(TopoDS::Face(faces_of(i).First())).GetType();
    const GeomAbs_SurfaceType b = BRepAdaptor_Surface(TopoDS::Face(faces_of(i).Last())).GetType();
    if ((a == GeomAbs_Sphere && b == GeomAbs_BSplineSurface) || (a == GeomAbs_BSplineSurface && b == GeomAbs_Sphere)) {
      fillet.Add(1.0, TopoDS::Edge(faces_of.FindKey(i)));
      ++edges;
    }
  }
  CHECK(edges == 16);
  try {
    OCC_CATCH_SIGNALS
    fillet.Build();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the rounding raised '%s'\n", failure.what());
    return TopoDS_Shape();
  }
  if (!fillet.IsDone()) {
    return TopoDS_Shape();
  }
  for (int i = 1; i <= fillet.NbSurfaces(); ++i) {
    for (const TopoDS_Shape& face : fillet.NewFaces(i)) {
      roundings.Append(face);
    }
  }
  return fillet.Shape();
}

void test_roundings_taken_away_at_once() {
  const TopoDS_Shape shape = body(20.0);
  CHECK(!shape.IsNull());
  if (shape.IsNull()) {
    return;
  }
  NCollection_List<TopoDS_Shape> roundings;
  const TopoDS_Shape round = rounded(shape, roundings);
  CHECK(!round.IsNull());
  if (round.IsNull()) {
    return;
  }
  CHECK(roundings.Extent() == 16);
  BRepAlgoAPI_Defeaturing defeature;
  defeature.SetShape(round);
  defeature.AddFacesToRemove(roundings);
  defeature.SetRunParallel(false);
  defeature.SetToFillHistory(true);
  defeature.Build();
  CHECK(defeature.IsDone());
  CHECK(!defeature.HasErrors());
  if (!defeature.IsDone() || defeature.HasErrors()) {
    return;
  }
  const TopoDS_Shape plain = defeature.Shape();
  std::printf("roundings taken away: %d faces, %d edges, %.4f mm3 (the body %.4f mm3)\n",
              port::count_of(plain, TopAbs_FACE), port::count_of(plain, TopAbs_EDGE),
              std::abs(port::volume_of(plain)), std::abs(port::volume_of(shape)));
  CHECK(port::valid(plain));
  CHECK(port::count_of(plain, TopAbs_FACE) == 14);
  CHECK(port::count_of(plain, TopAbs_EDGE) == port::count_of(shape, TopAbs_EDGE));
  CHECK(std::abs(std::abs(port::volume_of(plain)) - std::abs(port::volume_of(shape))) <=
        1e-6 * std::abs(port::volume_of(shape)));
  const TopoDS_Shape inside = offset_of("roundings taken away", plain);
  const TopoDS_Shape inside_body = offset_of("the body", shape);
  CHECK(!inside.IsNull());
  CHECK(!inside_body.IsNull());
  if (inside.IsNull() || inside_body.IsNull()) {
    return;
  }
  CHECK(port::valid(inside));
  const double v = std::abs(port::volume_of(inside));
  const double v_body = std::abs(port::volume_of(inside_body));
  std::printf("their offsets: %.4f and %.4f mm3\n", v, v_body);
  CHECK(std::abs(v - v_body) <= 1e-5 * v_body);
}

} // namespace

MITCAD_PORT_TEST("2968", test_ball_seam_across_a_crease_offset_inside);
MITCAD_PORT_TEST("2968", test_roundings_taken_away_at_once);
