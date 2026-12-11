// SPDX-License-Identifier: MIT
// Shell of a prism whose side is a surface of extrusion, notched at its top
// (mitcad#4257, follow-up of mitcad#4249; OCCT port patch 4257). The
// geometry kernel's wall, the top removed, came back valid but with the top
// rebuilt across the opening, no wall's end at the top and no inside wall
// along the notch: the side's section with the top, closed where the
// outline closes and cut in two by the notch, had one piece trimmed across
// the notch.
//
// The bodies are made with OCCT as in the port's test of the patch
// (geometry/tests/port/p4257-thick-solid-of-a-notched-surface-of-extrusion.cpp),
// their faces named N1, N2, ...: an ellipse 2400 x 1440.316 and the closed
// periodic spline of mitcad#4249 (2450 mm across) extruded 1000 up, a box
// notch 150 wide (x -75..75, y 645..795, z 500..1000) cut from the top
// (flush with it). Each shelled by MitCad's shell 10 mm inside, Sharp, the
// top removed:
// - one valid solid, the same as the wall by construction, the body less
//   the cavity (the outline offset 10 inside in its plane, extruded from
//   z 10 to the top, less the notch grown by 10): every face of either
//   within 0.01 mm of the other's faces (compared by points: the volumes
//   integrated over these faces scatter with the integration's precision,
//   and booleans of the two coincident spline walls fail);
// - the inside of every kept face's wall named offset(<face>), the notch's
//   four faces among them;
// - the cavity (0, 0, 500), under the removed top (0, 0, 995) and the notch
//   (0, 700, 995) outside the wall; the bottom wall (0, 0, 5), the notch's
//   back wall (0, 640, 995) and beside the notch (-80, 700, 995) inside it.
// The check that refuses a wall closed over a removed face's opening
// (detail::closed_opening_error): a block 100 x 80 x 50, its top removed,
// against the block itself as the wall: refused in words; against its
// right wall 5 thick: no refusal; the elliptic body against its wall: no
// refusal.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <memory>
#include <set>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <Poly_Triangulation.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../src/shell_cavity.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 10.0;
constexpr double kHeight = 1000.0;

TopoDS_Edge ellipse() {
  return BRepBuilderAPI_MakeEdge(gp_Elips(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 1200.0, 720.158));
}

TopoDS_Edge spline() {
  const double xy[8][2] = {{1329.42857143, -60.0},  {1031.14285714, 747.428571429},  {0.0, 706.285714286},
                           {-1031.14285714, 747.428571429}, {-1329.42857143, -60.0}, {-851.142857143, -507.428571429},
                           {0.0, -1066.28571429}, {851.142857143, -507.428571429}};
  NCollection_Array1<gp_Pnt> poles(1, 8);
  for (int i = 0; i < 8; ++i) {
    poles.SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], 0.0));
  }
  NCollection_Array1<double> knots(1, 9);
  NCollection_Array1<int> mults(1, 9);
  for (int i = 1; i <= 9; ++i) {
    knots.SetValue(i, i - 1.0);
    mults.SetValue(i, 1);
  }
  return BRepBuilderAPI_MakeEdge(occ::handle<Geom_BSplineCurve>(new Geom_BSplineCurve(poles, knots, mults, 3, true)));
}

TopoDS_Face face_of(const TopoDS_Edge& outline) {
  return BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(outline).Wire(), true);
}

ShapePtr named(const TopoDS_Shape& solid) {
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(solid, faces);
}

// The outline extruded 1000 up, the notch cut from its top, faces named.
ShapePtr notched(const TopoDS_Edge& outline) {
  const TopoDS_Shape body = BRepPrimAPI_MakePrism(face_of(outline), gp_Vec(0, 0, kHeight)).Shape();
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-75.0, 645.0, 500.0), 150.0, 150.0, 500.0).Shape();
  BRepAlgoAPI_Cut cut(body, notch);
  CHECK(cut.IsDone() && !cut.HasErrors());
  return named(cut.Shape());
}

// The body less the cavity (see the header); null where it cannot be built.
TopoDS_Shape wall_by_construction(const TopoDS_Edge& outline, const TopoDS_Shape& body) {
  BRepOffsetAPI_MakeOffset inner(face_of(outline), GeomAbs_Arc);
  inner.Perform(-kWall);
  CHECK(inner.IsDone());
  if (!inner.IsDone()) {
    return TopoDS_Shape();
  }
  gp_Trsf up;
  up.SetTranslation(gp_Vec(0, 0, kWall));
  const TopoDS_Shape floor =
      BRepBuilderAPI_Transform(BRepBuilderAPI_MakeFace(TopoDS::Wire(inner.Shape()), true).Face(), up, true).Shape();
  const TopoDS_Shape hollow = BRepPrimAPI_MakePrism(floor, gp_Vec(0, 0, kHeight - kWall)).Shape();
  const TopoDS_Shape grown = BRepPrimAPI_MakeBox(gp_Pnt(-85.0, 635.0, 490.0), 170.0, 300.0, 600.0).Shape();
  BRepAlgoAPI_Cut cavity(hollow, grown);
  CHECK(cavity.IsDone() && !cavity.HasErrors());
  if (!cavity.IsDone() || cavity.HasErrors()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut wall(body, cavity.Shape());
  CHECK(wall.IsDone() && !wall.HasErrors());
  if (!wall.IsDone() || wall.HasErrors()) {
    return TopoDS_Shape();
  }
  return wall.Shape();
}

// Whether every face of `a` lies on the faces of `b`: points of each face of
// `a` (the nodes of a mesh of a copy, at most about 40 a face) all within
// the import's geometric tolerance, 0.01 mm, of `b`'s faces. Checked both
// ways it compares the two solids' boundaries. Not by booleans: the wall's
// offset surfaces and the construction's extruded offset curves coincide
// only within their approximation, and the cuts of the spline's wall
// against its construction failed or left the whole wall in the bundle
// checks of mitcad#4257, with or without a fuzzy value.
bool on_faces_of(const TopoDS_Shape& a, const TopoDS_Shape& b, const char* what) {
  constexpr double kTolerance = 0.01;
  TopoDS_Compound faces;
  BRep_Builder builder;
  builder.MakeCompound(faces);
  for (TopExp_Explorer it(b, TopAbs_FACE); it.More(); it.Next()) {
    builder.Add(faces, it.Current());
  }
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(a, true, false).Shape();
  const BRepMesh_IncrementalMesh mesher(copy, 2.0, false, 0.3, false);
  double farthest = 0.0;
  int points = 0;
  for (TopExp_Explorer it(copy, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> mesh = BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location);
    if (mesh.IsNull()) {
      std::printf("%s: a face without a mesh\n", what);
      return false;
    }
    const int nodes = mesh->NbNodes();
    const int step = std::max(1, nodes / 40);
    for (int i = 1; i <= nodes; i += step) {
      const gp_Pnt p = mesh->Node(i).Transformed(location.Transformation());
      BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), faces);
      if (!distance.IsDone()) {
        std::printf("%s: no distance at (%.3f, %.3f, %.3f)\n", what, p.X(), p.Y(), p.Z());
        return false;
      }
      if (distance.Value() > kTolerance) {
        std::printf("%s: (%.3f, %.3f, %.3f) is %.4g mm off\n", what, p.X(), p.Y(), p.Z(), distance.Value());
      }
      farthest = std::max(farthest, distance.Value());
      ++points;
    }
  }
  std::printf("%s: %d points, the farthest %.3g mm off\n", what, points, farthest);
  return points > 0 && farthest <= kTolerance;
}

// The index of the body's face lying at z = `z` (its box within 1e-3 of it).
int face_at_height(const Shape& body, double z) {
  for (int i = 0; i < body.face_count(); ++i) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(body.face(i), box, false, false);
    double x0, y0, z0, x1, y1, z1;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z0 > z - 1e-3 && z1 < z + 1e-3) {
      return i;
    }
  }
  return -1;
}

TopAbs_State state_of(const Shape& solid, double x, double y, double z) {
  BRepClass3d_SolidClassifier classifier(solid.occt(), gp_Pnt(x, y, z), 1e-7);
  return classifier.State();
}

void check_shelled(const TopoDS_Edge& outline, const char* what) {
  const ShapePtr body = notched(outline);
  const int top = face_at_height(*body, kHeight);
  CHECK(top >= 0);
  if (top < 0) {
    return;
  }
  const std::string removed = body->face_names(top).front();
  ShellSpec spec;
  spec.faces = {removed};
  spec.inside = kWall;
  spec.rounded = false;
  spec.tangent_chain = false;
  ShapePtr wall;
  try {
    wall = shell("F9", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
  }
  CHECK(wall != nullptr);
  if (!wall) {
    return;
  }
  CHECK(BRepCheck_Analyzer(wall->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer it(wall->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  // The wall is the construction's: nothing left either way.
  const TopoDS_Shape expected = wall_by_construction(outline, body->occt());
  CHECK(!expected.IsNull());
  if (!expected.IsNull()) {
    CHECK(on_faces_of(wall->occt(), expected, "the wall on the construction"));
    CHECK(on_faces_of(expected, wall->occt(), "the construction on the wall"));
  }
  for (int i = 0; i < body->face_count(); ++i) {
    const std::string& name = body->face_names(i).front();
    if (name == removed) {
      continue;
    }
    const bool inside = !wall->find_faces("F9:offset(" + name + ")").empty();
    if (!inside) {
      std::fprintf(stderr, "%s: no inside of the wall along %s\n", what, name.c_str());
    }
    CHECK(inside);
  }
  CHECK(state_of(*wall, 0, 0, 500) == TopAbs_OUT);
  CHECK(state_of(*wall, 0, 0, 995) == TopAbs_OUT);
  CHECK(state_of(*wall, 0, 700, 995) == TopAbs_OUT);
  CHECK(state_of(*wall, 0, 0, 5) == TopAbs_IN);
  CHECK(state_of(*wall, 0, 640, 995) == TopAbs_IN);
  CHECK(state_of(*wall, -80, 700, 995) == TopAbs_IN);
}

void test_elliptic_prism() {
  check_shelled(ellipse(), "the elliptic prism");
}

void test_spline_extrusion() {
  check_shelled(spline(), "the spline extrusion");
}

void test_closed_opening_refused() {
  const ShapePtr block = named(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 100.0, 80.0, 50.0).Shape());
  const int top = face_at_height(*block, 50.0);
  CHECK(top >= 0);
  const std::set<int> removed = {top};
  // The block itself as the wall: closed over the whole top.
  const std::string closed = detail::closed_opening_error(*block, removed, 5.0, block->occt());
  std::printf("the block as its own wall: '%s'\n", closed.c_str());
  CHECK(!closed.empty());
  CHECK(closed.find("closed over the opening") != std::string::npos);
  // Its right wall: the block less its inside (5..95, 5..75, 5..51).
  const TopoDS_Shape inside = BRepPrimAPI_MakeBox(gp_Pnt(5, 5, 5), 90.0, 70.0, 46.0).Shape();
  BRepAlgoAPI_Cut cut(block->occt(), inside);
  CHECK(cut.IsDone() && !cut.HasErrors());
  CHECK(detail::closed_opening_error(*block, removed, 5.0, cut.Shape()).empty());
}

void test_elliptic_wall_not_refused() {
  const ShapePtr body = notched(ellipse());
  const int top = face_at_height(*body, kHeight);
  CHECK(top >= 0);
  const std::string removed = body->face_names(top).front();
  ShellSpec spec;
  spec.faces = {removed};
  spec.inside = kWall;
  spec.rounded = false;
  spec.tangent_chain = false;
  ShapePtr wall;
  try {
    wall = shell("F9", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the elliptic wall: %s\n", error.what());
  }
  CHECK(wall != nullptr);
  if (wall) {
    CHECK(detail::closed_opening_error(*body, {top}, kWall, wall->occt()).empty());
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_notched_extrusion) {
  test::guarded("test_elliptic_prism", test::test_elliptic_prism);
  test::guarded("test_spline_extrusion", test::test_spline_extrusion);
  test::guarded("test_closed_opening_refused", test::test_closed_opening_refused);
  test::guarded("test_elliptic_wall_not_refused", test::test_elliptic_wall_not_refused);
  if (test::failures == 0) {
    std::puts("test_shell_notched_extrusion: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
