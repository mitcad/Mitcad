// SPDX-License-Identifier: MIT
// Thicken of a loft and its mirrored copy stitched into one sheet
// (mitcad#8125, GitHub mitcad/Mitcad#2151). As reported: a curve extruded
// into a surface (F3), trimmed, a surface loft (F13) from the trim's free
// edge, mirrored (F15:inst1) and the two stitched where they meet, x -25 to 0,
// y -26 to 26 and z -42.6 to 42.6 together.
//
// The trim's edge is a spline continuous in its first derivative only across
// its knots, and so are the loft and its copy. A symmetric Thicken offsets the
// sheet by half first: only C0 across those knots, and, as the two faces meet
// at an angle, lengthened to their meeting line, with one more knot there. Cut
// at its knots, the half-way sheet kept C0 pieces (the knot on the face's
// boundary cannot be cut at) and the thicken was refused naming both faces, or
// the pieces made no sound wall. It is built from the sheet to both sides now.
//
// Each wall is one closed valid solid, holds the points just inside the
// thickness over and under both faces and along their join and not those just
// outside it. A wall past the faces' curvature is refused naming a face.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_PointsToBSpline.hxx>
#include <GeomAbs_Shape.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/sketch_ref.hpp"
#include "mitcad/geometry/surface_edits.hpp"
#include "mitcad/geometry/surface_offsets.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"
#include "mitcad/geometry/surfaces.hpp"
#include "mitcad/geometry/transform.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

// A smooth curve through the points.
g::PathCurve spline(const std::string& name, const std::vector<gp_Pnt>& points) {
  NCollection_Array1<gp_Pnt> through(1, static_cast<int>(points.size()));
  for (std::size_t i = 0; i < points.size(); ++i) {
    through.SetValue(static_cast<int>(i) + 1, points[i]);
  }
  const occ::handle<Geom_BSplineCurve> curve = GeomAPI_PointsToBSpline(through, 3, 8, GeomAbs_C2, 1.0e-6).Curve();
  g::PathCurve piece;
  piece.name = name;
  piece.curve = g::edge_curve(BRepBuilderAPI_MakeEdge(curve).Edge());
  return piece;
}

struct Sheet {
  g::ShapePtr shape;
  std::string face;  // the loft's
  std::string image; // its mirrored copy's
};

// The stitched sheet; at the mirror plane (z = 0) the loft ends in the curve
// of the extrusion moved by `lean` along x.
Sheet mirrored_loft(double lean) {
  const g::ShapePtr wall = g::extrude_sheet(
      "F3",
      {g::Path{spline("c2", {gp_Pnt(-6, -26, 30), gp_Pnt(-2, -12, 30), gp_Pnt(0, 0, 30), gp_Pnt(-2, 12, 30),
                      gp_Pnt(-6, 26, 30)})}},
      gp_Vec(), gp_Dir(0, 0, 1), 40.0, 0.0);
  g::TrimInput cut;
  cut.chains = {g::Path{spline("c4", {gp_Pnt(0, -60, 34), gp_Pnt(0, -20, 40), gp_Pnt(0, 0, 42.6), gp_Pnt(0, 20, 40),
                               gp_Pnt(0, 60, 34)})}};
  cut.direction = gp_Dir(1, 0, 0);
  const g::ShapePtr trimmed = g::trim_surface(*wall, cut, {gp_Pnt(0, 0, 60)});
  g::OpeningEdges opening;
  opening.at = {gp_Pnt(0, 0, 42.6)};
  g::Path from;
  for (const g::FreeEdgeCurve& free : g::opening_curves(*trimmed, opening)) {
    from.push_back({free.face, free.curve});
  }
  CHECK(from.size() == 1);
  const g::Path to = {spline("c5", {gp_Pnt(lean - 6, -26, 0), gp_Pnt(lean - 2, -12, 0), gp_Pnt(lean, 0, 0),
                                    gp_Pnt(lean - 2, 12, 0), gp_Pnt(lean - 6, 26, 0)})};
  const g::ShapePtr loft = g::loft_sheet("F13", {from, to}, false, false);
  g::Affine mirror;
  mirror.linear[2][2] = -1.0;
  const g::ShapePtr image = g::transform_shape(*loft, mirror, "F15:inst1");
  Sheet sheet;
  sheet.shape = g::stitch({loft.get(), image.get()}, 0.0);
  CHECK(loft->face_count() == 1 && loft->face_names(0).size() == 1);
  sheet.face = loft->face_names(0).front();
  sheet.image = "F15:inst1(" + sheet.face + ")";
  return sheet;
}

int count(const g::Shape& shape, TopAbs_ShapeEnum type) {
  int found = 0;
  for (TopExp_Explorer it(shape.occt(), type); it.More(); it.Next()) {
    ++found;
  }
  return found;
}

// The edge the sheet's two faces share.
TopoDS_Edge join_of(const g::Shape& sheet) {
  for (TopExp_Explorer a(sheet.face(0), TopAbs_EDGE); a.More(); a.Next()) {
    for (TopExp_Explorer b(sheet.face(1), TopAbs_EDGE); b.More(); b.Next()) {
      if (a.Current().IsSame(b.Current())) {
        return TopoDS::Edge(a.Current());
      }
    }
  }
  return {};
}

// The sheet thickened, checked against the thickness along its normals.
void check_wall(const std::string& what, const Sheet& sheet, double thickness, bool symmetric) {
  g::ShapePtr thick;
  try {
    thick = g::thicken("F16", *sheet.shape, thickness, symmetric);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what.c_str(), error.what());
  }
  CHECK(thick != nullptr);
  if (!thick) {
    return;
  }
  const double area = g::mass_properties(*sheet.shape).area;
  const double volume = g::volume(*thick);
  std::printf("%s: volume %.6f mm3, the area times the thickness %.6f, %d faces\n", what.c_str(), volume,
              area * std::abs(thickness), thick->face_count());
  CHECK(count(*thick, TopAbs_SOLID) == 1);
  CHECK(count(*thick, TopAbs_SHELL) == 1);
  CHECK(BRep_Tool::IsClosed(TopExp_Explorer(thick->occt(), TopAbs_SHELL).Current()));
  CHECK(BRepCheck_Analyzer(thick->occt()).IsValid());
  // The faces bend one way: to one side the wall holds a little more.
  CHECK_NEAR_TOL(volume, area * std::abs(thickness), 0.03);
  for (const std::string& face : {sheet.face, sheet.image}) {
    CHECK(!thick->find_faces("F16:front(" + face + ")").empty());
    CHECK(!thick->find_faces("F16:back(" + face + ")").empty());
    CHECK(!thick->find_faces("F16:wall(" + face + ")").empty());
  }
  const double low = symmetric ? -thickness / 2 : std::min(thickness, 0.0);
  const double high = symmetric ? thickness / 2 : std::max(thickness, 0.0);
  constexpr double kNear = 0.01;
  BRepClass3d_SolidClassifier solid(thick->occt());
  const auto holds = [&solid](const gp_Pnt& point) {
    solid.Perform(point, 1.0e-6);
    return solid.State() == TopAbs_IN;
  };
  int missing = 0;
  int beyond = 0;
  for (int f = 0; f < sheet.shape->face_count(); ++f) {
    const TopoDS_Face& face = sheet.shape->face(f);
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    for (const double s : {0.15, 0.5, 0.85}) {
      for (const double t : {0.15, 0.5, 0.85}) {
        gp_Pnt point;
        gp_Vec du;
        gp_Vec dv;
        surface->D1(u0 + (u1 - u0) * s, v0 + (v1 - v0) * t, point, du, dv);
        gp_Vec normal = du.Crossed(dv).Normalized();
        if (face.Orientation() == TopAbs_REVERSED) {
          normal.Reverse();
        }
        missing += holds(point.Translated(normal * (low + kNear))) ? 0 : 1;
        missing += holds(point.Translated(normal * (high - kNear))) ? 0 : 1;
        beyond += holds(point.Translated(normal * (low - kNear))) ? 1 : 0;
        beyond += holds(point.Translated(normal * (high + kNear))) ? 1 : 0;
      }
    }
  }
  // No gap where the halves meet: a symmetric wall holds their edge.
  if (symmetric) {
    const TopoDS_Edge join = join_of(*sheet.shape);
    CHECK(!join.IsNull());
    if (!join.IsNull()) {
      const BRepAdaptor_Curve curve(join);
      for (const double s : {0.1, 0.3, 0.5, 0.7, 0.9}) {
        const double at = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * s;
        missing += holds(curve.Value(at)) ? 0 : 1;
      }
    }
  }
  std::printf("%s: %d points of the wall missing, %d beyond it\n", what.c_str(), missing, beyond);
  CHECK(missing == 0);
  CHECK(beyond == 0);
}

void check_sheet(const Sheet& sheet) {
  CHECK(sheet.shape->face_count() == 2);
  CHECK(count(*sheet.shape, TopAbs_SOLID) == 0);
  CHECK(sheet.shape->find_faces(sheet.face).size() == 1);
  CHECK(sheet.shape->find_faces(sheet.image).size() == 1);
  // As the trim's edge gives them: more than C0, less than C2, or the test
  // says nothing.
  CHECK(BRep_Tool::Surface(sheet.shape->face(0))->Continuity() == GeomAbs_C1);
  CHECK(BRep_Tool::Surface(sheet.shape->face(1))->Continuity() == GeomAbs_C1);
}

// The reported sheet: the halves meet 48 degrees off a smooth join.
void test_the_reported_sheet_thickens_symmetrically() {
  const Sheet sheet = mirrored_loft(-19.0);
  check_sheet(sheet);
  check_wall("the reported sheet, 2 mm symmetric", sheet, 2.0, true);
}

// Leaning less, the kernel put the knot on the faces' boundary.
void test_a_flatter_sheet_thickens_to_every_side() {
  const Sheet sheet = mirrored_loft(-6.0);
  check_sheet(sheet);
  check_wall("the flatter sheet, 2 mm symmetric", sheet, 2.0, true);
  check_wall("the flatter sheet, 2 mm", sheet, 2.0, false);
  check_wall("the flatter sheet, -2 mm", sheet, -2.0, false);
}

// 60 mm to each side of faces that bend with 19 to 36 mm.
void test_a_wall_past_the_curvature_is_refused_naming_a_face() {
  const Sheet sheet = mirrored_loft(-6.0);
  try {
    g::thicken("F16", *sheet.shape, 120.0, true);
    std::fprintf(stderr, "120 mm symmetric: no error, expected a refusal\n");
    CHECK(false);
  } catch (const std::exception& error) {
    const std::string message = error.what();
    std::printf("120 mm symmetric: %s\n", message.c_str());
    CHECK(message.find("curved more tightly than the thickness") != std::string::npos);
    const std::size_t places = message.find("\"places\":");
    CHECK(places != std::string::npos && message.find(sheet.face, places) != std::string::npos);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(thicken_mirrored_loft) {
  test::guarded("test_the_reported_sheet_thickens_symmetrically",
                test::test_the_reported_sheet_thickens_symmetrically);
  test::guarded("test_a_flatter_sheet_thickens_to_every_side", test::test_a_flatter_sheet_thickens_to_every_side);
  test::guarded("test_a_wall_past_the_curvature_is_refused_naming_a_face",
                test::test_a_wall_past_the_curvature_is_refused_naming_a_face);
  if (test::failures == 0) {
    std::puts("test_thicken_mirrored_loft: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
