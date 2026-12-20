// SPDX-License-Identifier: MIT
// Port patch 4956: the defeaturing (BOPAlgo_RemoveFeatures) does not grow a
// face round its periodic direction where both its sides across that
// direction run on tangentially into faces that stay: a rounding between two
// kept faces, next to a removed feature along its length, is grown along its
// length only. Stock such a face was grown round like any periodic face, by
// the reach (the kernel's own: the feature's diagonal), so that it closed all
// the way round. On a reported plate (mitcad#4956) a pocket's foot rounding,
// its range starting at its seam on its edge with the chamfer, closed with
// its seam on that edge and the gap's faces were trimmed to the wrong pieces
// (134 mm3 added where about 22 are taken); on the wedge of port test 3818
// the corner roundings closed round made the strips' removal take 84 s and
// fail. With the patch both come away right (the plate in the OCCT lab's
// case 4956-pocket-far-walls-group-removed, the wedge here).
//
// A first version of the patch turned the seam of such a closed face off its
// edge instead; the wedge's removal then ran past 900 s (bundle check:
// geometry.port.3818 and a reported nut's roundings slowed to their limits).

#include <cmath>
#include <functional>

#include <BOPAlgo_Alerts.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeSegment.hxx>
#include <Geom_Circle.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// The optimal bounding box of a shape: x0, y0, z0, x1, y1, z1.
struct Extent {
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
};

Extent extent_of(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  Extent e;
  box.Get(e.x0, e.y0, e.z0, e.x1, e.y1, e.z1);
  return e;
}

// The faces of the shape whose extent passes the test.
NCollection_List<TopoDS_Shape> faces_where(const TopoDS_Shape& shape,
                                           const std::function<bool(const TopoDS_Face&, const Extent&)>& keep) {
  NCollection_List<TopoDS_Shape> faces;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    if (keep(face, extent_of(face))) {
      faces.Append(face);
    }
  }
  return faces;
}

// Removes the faces with the given reach (0: the kernel's own); a null shape
// when the removal fails or is refused.
TopoDS_Shape removed(const TopoDS_Shape& body, const NCollection_List<TopoDS_Shape>& faces, double reach) {
  BRepAlgoAPI_Defeaturing maker;
  maker.SetShape(body);
  maker.AddFacesToRemove(faces);
  maker.SetRunParallel(false);
  maker.SetToFillHistory(false);
  if (reach > 0.0) {
    maker.SetMaximumFaceExtension(reach);
  }
  maker.Build();
  if (!maker.IsDone() || maker.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature))) {
    return TopoDS_Shape();
  }
  return maker.Shape();
}

// A box 30 x 10 x 10, its edge between the top and the front (y = 0, z = 10)
// rounded with 2, and a boss x 12 to 18, y -3 to 5, z 5 to 12 fused on: the
// rounding cut in two pieces, each running on tangentially into the top and
// the front across it, the boss's six faces beside them along it. The boss
// removed with a reach of 6 and with the kernel's own: the pieces grow along
// their length (not round) and meet; the result is the rounded box.
void test_rounding_between_kept_faces_grown_along() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(30, 10, 10)).Shape();
  const auto front_top = [](const gp_Pnt& p) { return std::abs(p.Y()) < 1e-9 && std::abs(p.Z() - 10.0) < 1e-9; };
  const TopoDS_Shape rounded = port::rounded(box, port::edges_where(box, front_top), 2.0);
  CHECK(!rounded.IsNull());
  if (rounded.IsNull()) {
    return;
  }
  const TopoDS_Shape boss = BRepPrimAPI_MakeBox(gp_Pnt(12, -3, 5), gp_Pnt(18, 5, 12)).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Fuse(rounded, boss).Shape(), true, true, false);
  unify.Build();
  const TopoDS_Shape body = unify.Shape();
  CHECK(port::valid(body));
  // The rounding's two pieces, each starting at its surface's period origin
  int pieces = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Cylinder) {
      ++pieces;
      CHECK(std::abs(surface.FirstUParameter()) < 1e-12);
    }
  }
  CHECK(pieces == 2);
  const NCollection_List<TopoDS_Shape> feature = faces_where(body, [](const TopoDS_Face&, const Extent& e) {
    return e.x0 > 12.0 - 1e-6 && e.x1 < 18.0 + 1e-6 && (e.y0 < -1e-6 || e.z1 > 10.0 + 1e-6);
  });
  CHECK(feature.Extent() == 6);
  const double expected = 3000.0 - 30.0 * (4.0 - kPi);
  for (const double reach : {6.0, 0.0}) {
    const TopoDS_Shape shape = removed(body, feature, reach);
    CHECK(!shape.IsNull());
    if (shape.IsNull()) {
      continue;
    }
    CHECK(port::valid(shape));
    CHECK_NEAR_TOL(port::volume_of(shape), expected, 1e-4);
    // The box's six faces and the rounding, its pieces one face again.
    CHECK(port::count_of(shape, TopAbs_FACE) == 7);
  }
}

// The wedge of port test 3818: radius 120, its sides at +-30 degrees from the
// apex at the origin, its corners rounded with c, from z = 0 to 2c.
TopoDS_Shape wedge(double R, double c) {
  const double t = std::sqrt((R - c) * (R - c) - c * c);
  const double c30 = std::cos(kPi / 6.0);
  const double cx = t * c30 + c * 0.5;
  const double cy = t * 0.5 - c * c30;
  const double phi = std::atan2(cy, cx);
  const double deg = kPi / 180.0;
  const double at = c * c30 / 0.5;
  const auto arc = [](double x, double y, double r, double from, double to) {
    const occ::handle<Geom_Circle> circle = new Geom_Circle(gp_Ax2(gp_Pnt(x, y, 0), gp::DZ(), gp::DX()), r);
    return BRepBuilderAPI_MakeEdge(circle, from, to).Edge();
  };
  const auto segment = [](const gp_Pnt& a, const gp_Pnt& b) {
    return BRepBuilderAPI_MakeEdge(GC_MakeSegment(a, b).Value()).Edge();
  };
  BRepBuilderAPI_MakeWire wire;
  wire.Add(segment(gp_Pnt(at * c30, -at * 0.5, 0), gp_Pnt(t * c30, -t * 0.5, 0)));
  wire.Add(arc(cx, -cy, c, -120.0 * deg, -phi));
  wire.Add(arc(0, 0, R, -phi, phi));
  wire.Add(arc(cx, cy, c, phi, 120.0 * deg));
  wire.Add(segment(gp_Pnt(t * c30, t * 0.5, 0), gp_Pnt(at * c30, at * 0.5, 0)));
  wire.Add(arc(2.0 * c, 0, c, 120.0 * deg, 240.0 * deg));
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 2.0 * c)).Shape();
}

// The wedge's top outline rounded with 10, its bottom outline with 9.99: a
// strip 0.01 high of each side face left between the two roundings. The six
// strips removed with the kernel's own reach. The bottom's corner roundings
// (spindle tori) and the top's corner spheres run on tangentially into the
// straight roundings on both sides round their axis: with the patch they are
// grown across the strips only, and the strips come away (stock they were
// grown all the way round, and the removal took 84 s in the lab and was
// refused).
void test_wedge_strips_removed() {
  const TopoDS_Shape body = wedge(120.0, 10.0);
  const auto at_height = [](double z) {
    return [z](const gp_Pnt& p) { return std::abs(p.Z() - z) < 1.0e-6; };
  };
  const TopoDS_Shape top = port::rounded(body, port::edges_where(body, at_height(20.0)), 10.0);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  const TopoDS_Shape smaller = port::rounded(top, port::edges_where(top, at_height(0.0)), 9.99);
  CHECK(!smaller.IsNull());
  if (smaller.IsNull()) {
    return;
  }
  const NCollection_List<TopoDS_Shape> strips = faces_where(smaller, [](const TopoDS_Face&, const Extent& e) {
    return e.z1 - e.z0 > 1.0e-6 && e.z1 - e.z0 < 1.0;
  });
  CHECK(strips.Extent() == 6);
  const TopoDS_Shape shape = removed(smaller, strips, 0.0);
  CHECK(!shape.IsNull());
  if (shape.IsNull()) {
    return;
  }
  CHECK(port::valid(shape));
  // The strips are 0.01 high: the roundings grown across them change the
  // volume by far less than a cubic millimetre.
  CHECK(std::abs(port::volume_of(shape) - port::volume_of(smaller)) < 1.0);
  CHECK(port::count_of(shape, TopAbs_FACE) == port::count_of(smaller, TopAbs_FACE) - 6);
}

// The bar of the first version's test: 20 x 10 x 5, its end a step of 3 x 2
// (x 17 to 20, z 0 to 2) with a rounding of 3 from the step's top up to the
// bar's top, a cylinder sector about (17, y, 2) whose parameter runs from 0
// at the step (x = 20, z = 2) to pi/2 at the top. Its side at the step runs
// into the step's end face, the one removed: the rounding is grown round as
// before and closes the gap down to the bottom at x = 17 + sqrt(5).
TopoDS_Shape stepped_bar() {
  const TopoDS_Shape bar = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(17, 10, 5)).Shape();
  const TopoDS_Shape step = BRepPrimAPI_MakeBox(gp_Pnt(17, 0, 0), gp_Pnt(20, 10, 2)).Shape();
  const TopoDS_Shape rounding =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(17, 10, 2), -gp::DY(), gp::DX()), 3.0, 10.0, 0.5 * kPi).Shape();
  const TopoDS_Shape fused = BRepAlgoAPI_Fuse(BRepAlgoAPI_Fuse(bar, step).Shape(), rounding).Shape();
  ShapeUpgrade_UnifySameDomain unify(fused, true, true, false);
  unify.Build();
  return unify.Shape();
}

// The section's area: the bar 17 x 5, and beyond x = 17 the circle of 3
// about (17, 2) above z = 0 (half the disc less half the segment below z = 0).
double section_area() {
  const double segment = 9.0 * std::acos(2.0 / 3.0) - 2.0 * std::sqrt(5.0);
  return 85.0 + 4.5 * kPi - 0.5 * segment;
}

// The step's end face removed with the kernel's own reach: the same with and
// without the patch.
void test_step_end_removed_with_the_kernels_reach() {
  const TopoDS_Shape body = stepped_bar();
  CHECK(port::valid(body));
  CHECK_NEAR_TOL(port::volume_of(body), 10.0 * (85.0 + 6.0 + 2.25 * kPi), 1e-6);
  const NCollection_List<TopoDS_Shape> end = faces_where(body, [](const TopoDS_Face&, const Extent& e) {
    return std::abs(e.x0 - 20.0) < 1e-6 && std::abs(e.x1 - 20.0) < 1e-6;
  });
  CHECK(end.Extent() == 1);
  if (end.Extent() != 1) {
    return;
  }
  const TopoDS_Shape shape = removed(body, end, 0.0);
  CHECK(!shape.IsNull());
  if (shape.IsNull()) {
    return;
  }
  CHECK(port::valid(shape));
  CHECK_NEAR_TOL(port::volume_of(shape), 10.0 * section_area(), 1e-4);
  // The bottom, the top, the end x = 0, the sides y = 0 and y = 10 and the
  // rounding.
  CHECK(port::count_of(shape, TopAbs_FACE) == 6);
}

} // namespace

MITCAD_PORT_TEST("4956", test_rounding_between_kept_faces_grown_along);
MITCAD_PORT_TEST("4956", test_wedge_strips_removed);
MITCAD_PORT_TEST("4956", test_step_end_removed_with_the_kernels_reach);
