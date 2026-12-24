// SPDX-License-Identifier: MIT
// Port patch 6284 (mitcad#6284): the pieces a rolled end cuts past the
// stripe's ends (RolledCutToEnd) go on from the rounding as one surface:
// made with the rounding's form of sections, each starting with the
// rounding's last row, and the rounding's surface ending there.
//
// The handle of port patches 4776's and 4895's tests: a cylinder of radius
// 8 (z 1..30) with a crescent groove cut down to z = 5 (the inside of a
// circle of radius 5.5 whose centre lies 12 from the axis), its floor a lens
// at most 1.5 wide. The floor's edge with the groove's wall rounded with 2:
// the ball rolls on the floor's outer edge and, past the groove's lips, on
// until it touches the handle's side, a piece past each lip. Without the
// patch the middle one has rational sections (degree 2, 3 poles across) and
// runs on past the lips, the pieces there have quasi-angular ones (degree 6,
// 7 poles) though their sections are 62 to 63 degrees wide, the last one
// measured as 297: surfaces no join takes as one, three faces where the bodies the
// files store have one. With it the three have one form, meet row by row,
// and the faces' join makes them one face: the handle has five.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <Geom_BSplineSurface.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "../../src/face_join.hpp"
#include "port_test.hpp"

namespace {

// The handle with its groove; `downwards`: the groove's cylinder with its
// axis down from z = 40.
TopoDS_Shape grooved(bool downwards) {
  const gp_Dir       up(0.0, 0.0, 1.0);
  const TopoDS_Shape handle = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 1.0), up), 8.0, 29.0).Shape();
  const gp_Ax2       axis   = downwards ? gp_Ax2(gp_Pnt(0.0, 12.0, 40.0), up.Reversed(), gp_Dir(-1.0, 0.0, 0.0))
                                        : gp_Ax2(gp_Pnt(0.0, 12.0, 5.0), up, gp_Dir(1.0, 0.0, 0.0));
  const TopoDS_Shape groove = BRepPrimAPI_MakeCylinder(axis, 5.5, 35.0).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Cut(handle, groove).Shape());
  unify.Build();
  return unify.Shape();
}

double v_start(const occ::handle<Geom_BSplineSurface>& s) {
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  s->Bounds(u0, u1, v0, v1);
  return v0;
}

double v_end(const occ::handle<Geom_BSplineSurface>& s) {
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  s->Bounds(u0, u1, v0, v1);
  return v1;
}

// The largest distance between `a`'s last row of poles and `b`'s first.
double row_gap(const occ::handle<Geom_BSplineSurface>& a, const occ::handle<Geom_BSplineSurface>& b) {
  if (a->NbUPoles() != b->NbUPoles()) {
    return 1e100;
  }
  double gap = 0.0;
  for (int i = 1; i <= a->NbUPoles(); ++i) {
    gap = std::max(gap, a->Pole(i, a->NbVPoles()).Distance(b->Pole(i, 1)));
  }
  return gap;
}

void check_one_surface(const char* what, bool downwards) {
  const TopoDS_Shape body = grooved(downwards);
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [](const gp_Pnt& mid) {
    return std::abs(mid.X()) < 1e-4 && std::abs(mid.Y() - 6.5) < 1e-4 && std::abs(mid.Z() - 5.0) < 1e-4;
  });
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return;
  }
  BRepFilletAPI_MakeFillet fillet(body);
  fillet.Add(2.0, edges.front());
  const TopoDS_Shape result = port::built(fillet, what);
  CHECK(!result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
  if (result.IsNull()) {
    return;
  }
  std::vector<occ::handle<Geom_BSplineSurface>> pieces;
  std::vector<mitcad::geometry::Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer ex(result, TopAbs_FACE); ex.More(); ex.Next()) {
    const auto spline = occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(TopoDS::Face(ex.Current())));
    std::string name = "B:f" + std::to_string(k++);
    if (!spline.IsNull()) {
      name = "F2:fillet(E{F1:floor|F1:wall})#" + std::to_string(pieces.size());
      pieces.push_back(spline);
    }
    names.push_back({ex.Current(), {name}});
  }
  CHECK(pieces.size() == 3);
  if (pieces.size() != 3) {
    return;
  }
  std::sort(pieces.begin(), pieces.end(), [](const auto& a, const auto& b) { return v_start(a) < v_start(b); });
  for (const occ::handle<Geom_BSplineSurface>& piece : pieces) {
    std::printf("%s: a piece of degree %d across, %d poles, v %.9g to %.9g\n", what, piece->UDegree(),
                piece->NbUPoles(), v_start(piece), v_end(piece));
    CHECK(piece->UDegree() == pieces[1]->UDegree() && piece->NbUPoles() == pieces[1]->NbUPoles());
  }
  for (int i = 0; i < 2; ++i) {
    const double apart = std::abs(v_end(pieces[i]) - v_start(pieces[i + 1]));
    const double gap   = row_gap(pieces[i], pieces[i + 1]);
    std::printf("%s: piece %d ends %.3g along v from the next one's start, their rows %.3g mm apart\n", what, i,
                apart, gap);
    CHECK(apart < 1e-6);
    CHECK(gap < 1e-9);
  }
  // The join of the faces on one surface makes the three one face.
  const auto shape = std::make_shared<mitcad::geometry::Shape>(result, names);
  const mitcad::geometry::ShapePtr joined = mitcad::geometry::detail::join_same_surfaces(shape);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  std::printf("%s: %d faces, joined %d (expected 5)\n", what, shape->face_count(), joined->face_count());
  CHECK(joined->face_count() == 5);
  CHECK(port::valid(joined->occt()));
  // (The integration over a piece's pinched tip, where the ball touches the
  // side, is good to about 1e-3 mm3 of the 5681.)
  CHECK_NEAR_TOL(port::volume_of(joined->occt()), port::volume_of(result), 1e-6);
}

void test_rolled_end_pieces_go_on_from_the_rounding() {
  check_one_surface("the groove made upwards", false);
  check_one_surface("the groove made downwards", true);
}

} // namespace

MITCAD_PORT_TEST("6284", test_rolled_end_pieces_go_on_from_the_rounding);
