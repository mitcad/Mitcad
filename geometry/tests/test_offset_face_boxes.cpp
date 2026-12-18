// SPDX-License-Identifier: MIT
// Faces of offset surfaces get boxes of their own (mitcad#5402). The
// stored bodies of the `.ipt` import make a shell's inner faces as offsets
// of the body's faces (mitcad#5236); OCCT's box of such a face was taken
// as not holding it, so the face got an unbounded box and every lookup
// through a point (an appearance's faces) measured its distance from each
// such face with an extremum search on the offset: a part of a large
// assembly spent four and a half minutes applying its appearances. Each
// face's box (`face_boxes`) now holds the face and lies near its extent:
// an offset of a B-spline surface over part of its parameters, the same
// face moved (a located face), and an offset of a linear extrusion of a
// B-spline curve.

#include <array>
#include <cstdio>
#include <memory>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"

namespace {

using mitcad::geometry::face_boxes;
using mitcad::geometry::Shape;

// A bicubic B-spline surface over [0, 30] x [0, 20] whose height waves
// between 0 and 4 mm.
Handle(Geom_Surface) wavy_surface() {
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 4);
  for (int i = 1; i <= 4; ++i) {
    for (int j = 1; j <= 4; ++j) {
      const double z = ((i + j) % 2 == 0) ? 4.0 : 0.0;
      poles(i, j) = gp_Pnt(10.0 * (i - 1), 20.0 / 3.0 * (j - 1), z);
    }
  }
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 0.0;
  knots(2) = 1.0;
  NCollection_Array1<int> mults(1, 2);
  mults(1) = 4;
  mults(2) = 4;
  return new Geom_BSplineSurface(poles, knots, knots, mults, mults, 3, 3);
}

// A linear extrusion of a cubic B-spline curve in the plane z = 0 along a
// slanted direction.
Handle(Geom_Surface) extruded_surface() {
  NCollection_Array1<gp_Pnt> poles(1, 5);
  poles(1) = gp_Pnt(0, 0, 0);
  poles(2) = gp_Pnt(3, 4, 0);
  poles(3) = gp_Pnt(6, -3, 0);
  poles(4) = gp_Pnt(9, 5, 0);
  poles(5) = gp_Pnt(12, 0, 0);
  NCollection_Array1<double> knots(1, 3);
  knots(1) = 0.0;
  knots(2) = 0.5;
  knots(3) = 1.0;
  NCollection_Array1<int> mults(1, 3);
  mults(1) = 4;
  mults(2) = 1;
  mults(3) = 4;
  const Handle(Geom_Curve) curve = new Geom_BSplineCurve(poles, knots, mults, 3);
  return new Geom_SurfaceOfLinearExtrusion(curve, gp_Dir(1.5, 0.5, 5.0));
}

bool bounded(const std::array<double, 6>& box) {
  return box[3] - box[0] < 1e6 && box[4] - box[1] < 1e6 && box[5] - box[2] < 1e6;
}

// The face's only box holds a grid of points over the face (the whole of
// its parameters' rectangle) and lies within `limit` {xmin, ymin, zmin,
// xmax, ymax, zmax}: the hull of the basis's poles grown by the offset.
void check_box_of(const TopoDS_Face& face, const std::array<double, 6>& limit) {
  const auto shape = std::make_shared<Shape>(face);
  const std::vector<std::array<double, 6>> boxes = face_boxes(*shape);
  CHECK(boxes.size() == 1);
  if (boxes.size() != 1) {
    return;
  }
  const std::array<double, 6>& box = boxes[0];
  CHECK(bounded(box));
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface surface(face);
  Bnd_Box sampled;
  int outside = 0;
  for (int a = 0; a <= 30; ++a) {
    for (int b = 0; b <= 30; ++b) {
      const gp_Pnt p = surface.Value(u0 + (u1 - u0) * a / 30.0, v0 + (v1 - v0) * b / 30.0);
      sampled.Add(p);
      if (p.X() < box[0] || p.Y() < box[1] || p.Z() < box[2] || p.X() > box[3] || p.Y() > box[4] ||
          p.Z() > box[5]) {
        ++outside;
      }
    }
  }
  CHECK(outside == 0);
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  sampled.Get(x0, y0, z0, x1, y1, z1);
  constexpr double kMargin = 0.01;
  CHECK(box[0] > limit[0] - kMargin && box[1] > limit[1] - kMargin && box[2] > limit[2] - kMargin);
  CHECK(box[3] < limit[3] + kMargin && box[4] < limit[4] + kMargin && box[5] < limit[5] + kMargin);
  if (outside != 0 || !bounded(box)) {
    std::printf("  box %.3f %.3f %.3f .. %.3f %.3f %.3f, points %.3f %.3f %.3f .. %.3f %.3f %.3f, %d outside\n",
                box[0], box[1], box[2], box[3], box[4], box[5], x0, y0, z0, x1, y1, z1, outside);
  }
}

void test_an_offset_of_a_bspline_surface() {
  const Handle(Geom_Surface) offset = new Geom_OffsetSurface(wavy_surface(), 2.5);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(offset, 0.2, 0.8, 0.1, 0.9, 1e-7).Face();
  CHECK(!face.IsNull());
  // The basis's poles (x 0..30, y 0..20, z 0..4; a single span, all of them
  // for any stretch) grown by the offset's 2.5 mm.
  check_box_of(face, {-2.5, -2.5, -2.5, 32.5, 22.5, 6.5});
}

void test_a_moved_offset_face() {
  const Handle(Geom_Surface) offset = new Geom_OffsetSurface(wavy_surface(), -1.5);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(offset, 0.0, 1.0, 0.0, 1.0, 1e-7).Face();
  gp_Trsf move;
  move.SetTranslation(gp_Vec(100.0, -40.0, 25.0));
  // Moved by its location, its surface where it was.
  const TopoDS_Face moved = TopoDS::Face(BRepBuilderAPI_Transform(face, move, false).Shape());
  CHECK(!moved.Location().IsIdentity());
  // The basis's poles moved, grown by 1.5 mm.
  check_box_of(moved, {98.5, -41.5, 23.5, 131.5, -18.5, 30.5});
}

void test_an_offset_of_an_extrusion() {
  const Handle(Geom_Surface) offset = new Geom_OffsetSurface(extruded_surface(), 1.5);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(offset, 0.1, 0.9, 0.0, 4.0, 1e-7).Face();
  CHECK(!face.IsNull());
  // The curve's poles (x 0..12, y -3..5, z 0) and the same moved 4 mm
  // along the unit direction (1.144, 0.381, 3.814), grown by 1.5 mm.
  check_box_of(face, {-1.5, -4.5, -1.5, 14.65, 6.89, 5.32});
}

} // namespace

MITCAD_BUNDLED_TEST(offset_face_boxes) {
  test::guarded("an offset of a B-spline surface", test_an_offset_of_a_bspline_surface);
  test::guarded("a moved offset face", test_a_moved_offset_face);
  test::guarded("an offset of an extrusion", test_an_offset_of_an_extrusion);
  if (test::failures == 0) {
    std::puts("test_offset_face_boxes: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
