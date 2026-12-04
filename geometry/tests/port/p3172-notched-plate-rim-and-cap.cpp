// SPDX-License-Identifier: MIT
// Port patch 3172: the top loop of a notched spline plate rounded and
// chamfered, and a thick solid whose removed face has a notch at its edge
// (mitcad#3172).
//
// The plate: 1 mm thick, its outline the clamped cubic B-spline MitCad's
// sketch solver makes of the closed fitted spline through (500, 0),
// (379, 75.7), (0, 90), (-379, 75.7), (-500, 0), (-329, -65.7), (0, -110),
// (329, -65.7) (the poles and knots of p2979), closing at (500, 0), where the
// prism's side has its seam. A notch (a cylinder of 0.24, from z = 0.5 to 1)
// is centred on the outline at (0, -110), far from the seam.
//
// - Its top loop (the outline's two edges, from the notch round through the
//   closing point and back, and the notch's edge) rounded with 0.28: the
//   rim's guide runs on over the notch round the rim again (the spine stops
//   0.48 short of closing), so the side's seam lies on it twice, 522.40 and
//   2627.05 along it, 3e-13 and 1e-14 from it. The walk's end on the seam was
//   re-projected onto the guide (BRepBlend_Walking::CorrectExtremityOnOneRst)
//   and took the copy a run on by rounding; the piece's surface then failed
//   ("Weights values too small") and so did the fillet. Now the rounding
//   runs on over the notch (it is wider than the notch is deep, as port
//   patch 2970 builds it): near the notch it is the plate's rounding less
//   the notch, at the seam the plate's rounding. The same loop chamfered
//   0.4 across the top and 0.2 down failed the same way; at the seam it is
//   now the plate's chamfer.
// - Boxes whose top, removed by a thick solid (walls 2 inward, sharp
//   joins), has a square or a round notch at its front edge: the front face
//   meets the top along two edges, one each side of the notch, and the top's
//   section with the front face's offset is in two pieces. Only the piece
//   beside the edge met first was kept (BRepOffset_Inter3d::ContextIntByInt
//   intersects a pair of faces once), the top was left without its inner
//   loop, the walls were dropped as open and the offset failed. Now each
//   edge gets its own piece; each result is one valid solid of the volume
//   worked out by hand.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The plate's outline (as p2979's): end multiplicities 4, inner ones 1.
TopoDS_Shape plate() {
  const double knots[] = {0, 0.06880783975396905, 0.2516492871986325, 0.43449073464329596, 0.503298574397265,
                          0.59161088756643943, 0.75164928719863255, 0.91168768683082557, 1};
  const double poles[][2] = {{500, 2.6175130485686526e-17},
                             {497.57717286550189, 24.408742026855318},
                             {271.28641300038203, 141.15679919328019},
                             {-2.0187205634984714e-14, 52.830877387892812},
                             {-271.28641300038191, 141.15679919328022},
                             {-576.99031436478583, -16.562130973217403},
                             {-236.44921176585279, -84.621695498091256},
                             {-1.7661388911768267e-13, -126.35390207682782},
                             {236.44921176585305, -84.621695498091242},
                             {503.1096088675597, -31.327716109804115},
                             {500, 2.6175130485686526e-17}};
  const int                  nk = static_cast<int>(sizeof(knots) / sizeof(knots[0]));
  const int                  np = static_cast<int>(sizeof(poles) / sizeof(poles[0]));
  NCollection_Array1<double> k(1, nk);
  NCollection_Array1<int>    m(1, nk);
  for (int i = 1; i <= nk; ++i) {
    k(i) = knots[i - 1];
    m(i) = (i == 1 || i == nk) ? 4 : 1;
  }
  NCollection_Array1<gp_Pnt> p(1, np);
  for (int i = 1; i <= np; ++i) {
    p(i) = gp_Pnt(poles[i - 1][0], poles[i - 1][1], 0.0);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(p, k, m, 3);
  const TopoDS_Edge                    edge  = BRepBuilderAPI_MakeEdge(curve).Edge();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
}

// The notch: a cylinder of 0.24 about (0, -110), from z = 0.5 to 1.
TopoDS_Shape notch() {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, -110.0, 0.5), gp::DZ()), 0.24, 0.5).Shape();
}

// The edges and the face lying in the plane z = h.
std::vector<TopoDS_Edge> edges_at(const TopoDS_Shape& shape, double h) {
  return port::edges_where(shape, [h](const gp_Pnt& mid) { return std::abs(mid.Z() - h) < 1e-9; });
}

TopoDS_Face face_at(const TopoDS_Shape& shape, double h) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    double  x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    BRepBndLib::Add(f.Current(), box);
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(z0 - h) < 1e-6 && std::abs(z1 - h) < 1e-6) {
      return TopoDS::Face(f.Current());
    }
  }
  return TopoDS_Face();
}

// The rounding as MitCad builds it (geometry/src/dressup.cpp): the contours
// stopped where the given edges turn, carried across notches.
TopoDS_Shape rounded(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double r) {
  BRepFilletAPI_MakeFillet                               fillet(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  fillet.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (fillet.Contour(edge) == 0) {
      fillet.Add(r, edge);
    }
  }
  fillet.CarryChainsAcrossNotches();
  return port::built(fillet, "fillet");
}

// The chamfer as MitCad builds it: d1 on `face`, d2 on the edges' other
// faces, contours stopped where the edges turn, tangent edges taken.
TopoDS_Shape chamfered(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, const TopoDS_Face& face,
                       double d1, double d2) {
  BRepFilletAPI_MakeChamfer                              chamfer(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  chamfer.StopChainsAtTurns(given);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(d1, d2, edge, face);
    }
  }
  return port::built(chamfer, "chamfer");
}

bool one_valid_solid(const char* what, const TopoDS_Shape& result) {
  const bool ok = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  std::printf("%s: %s\n", what, ok ? "one valid solid" : "not one valid solid");
  CHECK(ok);
  return ok;
}

// What of a and b inside the box from (x, y, -0.5), dx by dy by 2, lies in
// one and not the other: both volumes at most 1e-6 (the plate's own volume
// integrates poorly, a small piece of it well).
void check_same_near(const char* what, const TopoDS_Shape& a, const TopoDS_Shape& b, double x, double y,
                     double dx, double dy) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(x, y, -0.5), dx, dy, 2.0).Shape();
  const TopoDS_Shape pa  = BRepAlgoAPI_Common(a, box).Shape();
  const TopoDS_Shape pb  = BRepAlgoAPI_Common(b, box).Shape();
  const double       ab  = port::volume_of(BRepAlgoAPI_Cut(pa, pb).Shape());
  const double       ba  = port::volume_of(BRepAlgoAPI_Cut(pb, pa).Shape());
  std::printf("%s: %.9f here, %.9f expected, differences %.3g and %.3g\n", what, port::volume_of(pa),
              port::volume_of(pb), ab, ba);
  CHECK(port::volume_of(pa) > 1.0);
  CHECK(std::abs(ab) < 1e-6 && std::abs(ba) < 1e-6);
}

void test_top_loop_rounded_over_the_notch() {
  const TopoDS_Shape             flat    = plate();
  const TopoDS_Shape             notched = BRepAlgoAPI_Cut(flat, notch()).Shape();
  const std::vector<TopoDS_Edge> loop    = edges_at(notched, 1.0);
  const std::vector<TopoDS_Edge> rim     = edges_at(flat, 1.0);
  std::printf("top loop: %d edges with the notch, %d without\n", static_cast<int>(loop.size()),
              static_cast<int>(rim.size()));
  CHECK(loop.size() == 3 && rim.size() == 1);
  const TopoDS_Shape result = rounded(notched, loop, 0.28);
  const TopoDS_Shape plain  = rounded(flat, rim, 0.28);
  if (!one_valid_solid("notched plate rounded", result) || !one_valid_solid("plate rounded", plain)) {
    return;
  }
  const TopoDS_Shape plain_less_notch = BRepAlgoAPI_Cut(plain, notch()).Shape();
  check_same_near("at the notch", result, plain_less_notch, -3.0, -113.0, 6.0, 6.0);
  check_same_near("at the seam", result, plain, 495.0, -5.0, 10.0, 10.0);
}

void test_top_loop_chamfered_past_the_seam() {
  const TopoDS_Shape             flat    = plate();
  const TopoDS_Shape             notched = BRepAlgoAPI_Cut(flat, notch()).Shape();
  const std::vector<TopoDS_Edge> loop    = edges_at(notched, 1.0);
  const std::vector<TopoDS_Edge> rim     = edges_at(flat, 1.0);
  const TopoDS_Face              top     = face_at(notched, 1.0);
  const TopoDS_Face              flat_top = face_at(flat, 1.0);
  CHECK(loop.size() == 3 && rim.size() == 1 && !top.IsNull() && !flat_top.IsNull());
  if (loop.size() != 3 || rim.size() != 1 || top.IsNull() || flat_top.IsNull()) {
    return;
  }
  const TopoDS_Shape result = chamfered(notched, loop, top, 0.4, 0.2);
  const TopoDS_Shape plain  = chamfered(flat, rim, flat_top, 0.4, 0.2);
  if (!one_valid_solid("notched plate chamfered", result) || !one_valid_solid("plate chamfered", plain)) {
    return;
  }
  check_same_near("at the seam", result, plain, 495.0, -5.0, 10.0, 10.0);
}

// A box 1000 x 600 x 10 with `cut` taken away, hollowed with walls 2 inward
// and its top removed: one valid solid of `expected` mm3.
void check_hollowed(const char* what, const TopoDS_Shape& cut, double expected) {
  const TopoDS_Shape box  = BRepPrimAPI_MakeBox(gp_Pnt(-500.0, -110.0, 0.0), 1000.0, 600.0, 10.0).Shape();
  const TopoDS_Shape body = BRepAlgoAPI_Cut(box, cut).Shape();
  const TopoDS_Face  top  = face_at(body, 10.0);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  NCollection_List<TopoDS_Shape> removed;
  removed.Append(top);
  BRepOffsetAPI_MakeThickSolid maker;
  maker.MakeThickSolidByJoin(body, removed, -2.0, 1e-7, BRepOffset_Skin, false, false, GeomAbs_Intersection);
  if (!maker.IsDone()) {
    std::printf("%s: the thick solid failed\n", what);
    CHECK(maker.IsDone());
    return;
  }
  if (!one_valid_solid(what, maker.Shape())) {
    return;
  }
  const double volume = port::volume_of(maker.Shape());
  std::printf("%s: %.6f, expected %.6f\n", what, volume, expected);
  CHECK(std::abs(volume - expected) < 1e-6 * expected);
}

void test_cap_with_a_notch_hollowed() {
  const double pi = std::acos(-1.0);
  // The walls: the box less the notch, less the cavity (996 x 596 x 8) less
  // the notch's walls above the floor's offset (z 3 to 10).
  const double cavity = 996.0 * 596.0 * 8.0;
  const TopoDS_Shape square_notch = BRepPrimAPI_MakeBox(gp_Pnt(-2.4, -112.4, 5.0), 4.8, 4.8, 5.0).Shape();
  check_hollowed("square notch", square_notch, 6.0e6 - 4.8 * 2.4 * 5.0 - (cavity - 8.8 * 2.4 * 7.0));
  // (Round: the notch's walls a segment of the circle of 4.4 beyond the chord
  // 2 from its centre.)
  const double segment = 4.4 * 4.4 * std::acos(2.0 / 4.4) - 2.0 * std::sqrt(4.4 * 4.4 - 4.0);
  const TopoDS_Shape round_notch =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, -110.0, 5.0), gp::DZ()), 2.4, 5.0).Shape();
  check_hollowed("round notch", round_notch, 6.0e6 - pi * 2.4 * 2.4 * 5.0 / 2.0 - (cavity - segment * 7.0));
}

} // namespace

MITCAD_PORT_TEST("3172", test_top_loop_rounded_over_the_notch);
MITCAD_PORT_TEST("3172", test_top_loop_chamfered_past_the_seam);
MITCAD_PORT_TEST("3172", test_cap_with_a_notch_hollowed);
