// SPDX-License-Identifier: MIT
// The rounding round a whole tilted rim, continued as a wall's face is under a
// narrow face (W-355). Its B-spline surface closes on itself along the rim to
// 1e-14 mm, but the weights at its two ends differ in their last digits, so
// that it does not say that it closes; it was then extended past both ends,
// over itself.
// - Roundings of a cone's and of a cylinder's rim, cut by a tilted plane:
//   continued across the rim only, one seam where the ring closes.
// - The same with the weights at the last end off by 1e-14 of themselves,
//   whatever the kernel's rounding gave.
// - The boundary: a ring open by 0.01 mm is continued past its ends as before.
// The same rings where other operations ask whether a surface ends (W-492):
// Replace Face's target, a parting line's drafted surface, a shell's moved
// face, and a draft beside the surface's end. And a side extruded from a
// spline whose ends are 1e-7 mm apart, continued along its curve (W-494).

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <optional>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Precision.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "check_core.hpp"
#include "../src/cutouts.hpp"
#include "../src/replace.hpp"
#include "../src/surface_ends.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace detail = mitcad::geometry::detail;

using Spline = occ::handle<Geom_BSplineSurface>;

constexpr double kReach = 3.0;
constexpr double kLevel = 30.0;

// The rounding, `radius`, of the whole rim that a plane through (0, 0, 30),
// tilted by `tilt` about y, cuts on a cone or a cylinder about z.
TopoDS_Face rounded_rim(bool cone, double tilt, double radius) {
  const TopoDS_Shape post = cone ? BRepPrimAPI_MakeCone(20.0, 12.0, 45.0).Shape()
                                 : BRepPrimAPI_MakeCylinder(16.0, 45.0).Shape();
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, kLevel), gp_Dir(0, 1, 0)), tilt);
  const TopoDS_Shape above =
      BRepBuilderAPI_Transform(BRepPrimAPI_MakeBox(gp_Pnt(-60, -60, kLevel), gp_Pnt(60, 60, 100)).Shape(), turn, true)
          .Shape();
  BRepAlgoAPI_Cut cut(post, above);
  CHECK(cut.IsDone());
  const gp_Pln plane = gp_Pln(gp_Pnt(0, 0, kLevel), gp_Dir(0, 0, 1)).Transformed(turn);
  TopoDS_Edge rim;
  for (TopExp_Explorer ex(cut.Shape(), TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    if (!curve.IsNull() && plane.Distance(curve->Value(first)) < 1.0e-6 &&
        plane.Distance(curve->Value(first + 0.4 * (last - first))) < 1.0e-6) {
      rim = edge;
    }
  }
  CHECK(!rim.IsNull());
  if (rim.IsNull()) {
    return {};
  }
  BRepFilletAPI_MakeFillet fillet(cut.Shape());
  fillet.Add(radius, rim);
  fillet.Build();
  CHECK(fillet.IsDone());
  if (!fillet.IsDone()) {
    return {};
  }
  CHECK(fillet.Generated(rim).Extent() == 1);
  return fillet.Generated(rim).IsEmpty() ? TopoDS_Face() : TopoDS::Face(fillet.Generated(rim).First());
}

// `ring`'s surface as the face `continued` has it: across the rim always
// continued, along it only where the ring is open; the edges are the two sides
// and a seam, or two ends.
void check_continued(const TopoDS_Face& ring, const TopoDS_Face& continued, bool open, const char* what) {
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRep_Tool::Surface(ring)->Bounds(u0, u1, v0, v1);
  double a0 = 0.0, a1 = 0.0, b0 = 0.0, b1 = 0.0;
  BRep_Tool::Surface(continued)->Bounds(a0, a1, b0, b1);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(continued, TopAbs_EDGE, edges);
  int seams = 0;
  for (int i = 1; i <= edges.Extent(); ++i) {
    seams += BRep_Tool::IsClosed(TopoDS::Edge(edges(i)), continued) ? 1 : 0;
  }
  const bool valid = BRepCheck_Analyzer(continued).IsValid();
  std::printf("%s: across %.6g..%.6g to %.6g..%.6g, along %.6g..%.6g to %.6g..%.6g, %d edges, %d seams, valid %d\n",
              what, u0, u1, a0, a1, v0, v1, b0, b1, static_cast<int>(edges.Extent()), seams, valid ? 1 : 0);
  CHECK(a0 < u0 - Precision::PConfusion() && a1 > u1 + Precision::PConfusion());
  if (open) {
    CHECK(b0 < v0 - Precision::PConfusion() && b1 > v1 + Precision::PConfusion());
    CHECK(edges.Extent() == 4 && seams == 0);
  } else {
    CHECK(std::abs(b0 - v0) < Precision::PConfusion() && std::abs(b1 - v1) < Precision::PConfusion());
    CHECK(edges.Extent() == 3 && seams == 1);
    CHECK(valid);
  }
}

// The ring's face continued as a wall's under a narrow face, and as Replace
// Face continues a target and the faces beside it.
void check_faces_continued(const TopoDS_Face& ring, bool open, const char* what) {
  const std::array<double, 6> box{-25, -25, 0, 25, 25, 45};
  const std::optional<TopoDS_Face> wall = detail::continued_wall_face(ring, box, kReach);
  CHECK(wall.has_value());
  if (wall) {
    std::printf("a wall, ");
    check_continued(ring, *wall, open, what);
  }
  // (Continued by the box's diagonal, kReach.)
  Bnd_Box around;
  around.Update(0.0, 0.0, 0.0, kReach, 0.0, 0.0);
  std::printf("a target, ");
  check_continued(ring, detail::continued_face(ring, around), open, what);
}

// A parting line's drafted surface runs along its chain in u: the ring turned
// so is continued past its ends only where it is open, and says it closes.
void check_chain(const Spline& ring, bool open) {
  const Spline chain = occ::down_cast<Geom_BSplineSurface>(ring->Copy());
  chain->ExchangeUV();
  CHECK(!chain->IsUClosed());
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  chain->Bounds(u0, u1, v0, v1);
  const occ::handle<Geom_Surface> continued = detail::chain_surface_continued(chain, kReach);
  double a0 = 0.0, a1 = 0.0, b0 = 0.0, b1 = 0.0;
  continued->Bounds(a0, a1, b0, b1);
  std::printf("a chain, %s: along %.6g..%.6g to %.6g..%.6g\n", open ? "open" : "closed", u0, u1, a0, a1);
  if (open) {
    CHECK(a0 < u0 - Precision::PConfusion() && a1 > u1 + Precision::PConfusion());
  } else {
    CHECK(std::abs(a0 - u0) < Precision::PConfusion() && std::abs(a1 - u1) < Precision::PConfusion());
    CHECK(continued->IsUClosed());
  }
}

// A shell's face that closes on itself is not moved and continued past its
// edges on every side; an open one is.
void check_shell_face(const TopoDS_Face& ring, bool open) {
  Bnd_Box box;
  box.Update(-25.0, -25.0, 0.0, 25.0, 25.0, 45.0);
  CHECK(detail::moved_face_beyond(ring, box, 0.0, kReach).IsNull() == !open);
}

// A flat face across the edge at the ring's first end, leaning out past it
// when drafted, meets the ring past that end only where the ring has one.
void check_draft_beside_end(const TopoDS_Face& ring, bool open) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(ring);
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  surface->Bounds(u0, u1, v0, v1);
  TopoDS_Edge end;
  for (TopExp_Explorer ex(ring, TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, ring, first, last);
    if (!curve.IsNull() && std::abs(curve->Value(first).Y() - v0) < Precision::PConfusion() &&
        std::abs(curve->Value(last).Y() - v0) < Precision::PConfusion()) {
      end = edge;
    }
  }
  CHECK(!end.IsNull());
  if (end.IsNull()) {
    return;
  }
  CHECK(!BRep_Tool::IsClosed(end, ring));
  gp_Pnt middle;
  gp_Vec across;
  gp_Vec along;
  surface->D1(0.5 * (u0 + u1), v0, middle, across, along);
  const TopoDS_Face flat =
      BRepBuilderAPI_MakeFace(gp_Pln(middle, gp_Dir(along.Reversed())), -1.0, 1.0, -1.0, 1.0).Face();
  const std::optional<double> past = detail::drafted_past_end(end, ring, flat, gp_Dir(0, 0, 1), -0.1,
                                                              gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  std::printf("a draft beside the end, %s: %.6g mm past it\n", open ? "open" : "closed", past.value_or(0.0));
  CHECK(past.has_value() == open);
  // (The rim is about 30 mm above the fixed plane: 30 tan(0.1).)
  CHECK(!past || (*past > 2.0 && *past < 4.5));
}

// The side extruded from a spline round to its start: continued along its
// curve too, as beside a drafted parting line (replace_by_slab's
// along_curves), only where the curve's ends are apart (W-494).
void check_extruded_spline() {
  for (const double gap : {1.0e-14, 1.0e-7, 0.01}) {
    NCollection_Array1<gp_Pnt> poles(1, 4);
    poles(1) = gp_Pnt(0, 0, 0);
    poles(2) = gp_Pnt(20, 10, 0);
    poles(3) = gp_Pnt(-20, 10, 0);
    poles(4) = gp_Pnt(gap, 0, 0);
    NCollection_Array1<double> knots(1, 2);
    knots(1) = 0.0;
    knots(2) = 1.0;
    NCollection_Array1<int> multiplicities(1, 2);
    multiplicities(1) = 4;
    multiplicities(2) = 4;
    const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, knots, multiplicities, 3);
    const occ::handle<Geom_Surface> side = new Geom_SurfaceOfLinearExtrusion(curve, gp_Dir(0, 0, 1));
    const TopoDS_Face face = BRepBuilderAPI_MakeFace(side, 0.0, 1.0, 0.0, 5.0, Precision::Confusion()).Face();
    Bnd_Box around;
    around.Update(0.0, 0.0, 0.0, kReach, 0.0, 0.0);
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(detail::continued_face(face, around, true), u0, u1, v0, v1);
    const bool open = gap > 1.0e-3;
    std::printf("an extruded spline, ends %g apart, says closed %d: along 0..1 to %.6g..%.6g, up 0..5 to %.6g..%.6g\n",
                gap, curve->IsClosed() ? 1 : 0, u0, u1, v0, v1);
    CHECK((u0 < -Precision::PConfusion() && u1 > 1.0 + Precision::PConfusion()) == open);
    CHECK((std::abs(u0) < Precision::PConfusion() && std::abs(u1 - 1.0) < Precision::PConfusion()) == !open);
    CHECK(v0 < -1.0 && v1 > 6.0);
    CHECK(detail::ends_meet(side, true) == !open && !detail::ends_meet(side, false));
  }
}

void test_whole_rim(bool cone, double tilt, double radius) {
  const TopoDS_Face ring = rounded_rim(cone, tilt, radius);
  CHECK(!ring.IsNull());
  if (ring.IsNull()) {
    return;
  }
  const Spline rounded = occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(ring));
  CHECK(!rounded.IsNull());
  if (rounded.IsNull()) {
    return;
  }
  // (With a last row of its own, should the kernel ever make it periodic.)
  const Spline spline = occ::down_cast<Geom_BSplineSurface>(rounded->Copy());
  spline->SetVNotPeriodic();
  const int last = spline->NbVPoles();
  double apart = 0.0;
  for (int i = 1; i <= spline->NbUPoles(); ++i) {
    apart = std::max(apart, spline->Pole(i, 1).Distance(spline->Pole(i, last)));
  }
  std::printf("%s, tilt %g, rounding %g: ends %.3g mm apart, says closed %d\n", cone ? "cone" : "cylinder", tilt,
              radius, apart, rounded->IsVClosed() ? 1 : 0);
  CHECK(apart < 1.0e-7);
  check_faces_continued(ring, false, "as rounded");
  const Spline off = occ::down_cast<Geom_BSplineSurface>(spline->Copy());
  const Spline open = occ::down_cast<Geom_BSplineSurface>(spline->Copy());
  for (int i = 1; i <= spline->NbUPoles(); ++i) {
    off->SetWeight(i, last, spline->Weight(i, 1) * (1.0 + 1.0e-14));
    open->SetPole(i, last, spline->Pole(i, 1).Translated(gp_Vec(0, 0, 0.01)));
  }
  CHECK(!off->IsVClosed());
  for (const bool ends : {false, true}) {
    const Spline& surface = ends ? open : off;
    const TopoDS_Face face = BRepBuilderAPI_MakeFace(surface, Precision::Confusion()).Face();
    check_faces_continued(face, ends, ends ? "open by 0.01" : "weights off");
    check_chain(surface, ends);
    check_shell_face(face, ends);
    check_draft_beside_end(face, ends);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(continued_ring) {
  test::guarded("a cone's rim", [] { test::test_whole_rim(true, 0.2, 5.0); });
  test::guarded("a cylinder's rim", [] { test::test_whole_rim(false, 0.3, 2.0); });
  test::guarded("an extruded spline", [] { test::check_extruded_spline(); });
  if (test::failures == 0) {
    std::puts("test_continued_ring: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
