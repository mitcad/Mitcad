// SPDX-License-Identifier: MIT
// The join of faces on one surface (join_same_surfaces) joins two planar
// pieces that lie 0.78e-6 mm apart, within the join's own tolerance for
// one surface (kOneSurface), into one valid face carrying both names
// (mitcad#5615). The merge writes the pieces' edges' curves on the joined
// plane; the edges of the piece off it lie 0.78e-6 mm from it, and with
// their tolerances left at 1e-7 mm the joined face was not valid and the
// join was refused: an extrusion of a sketch's touching profiles whose
// lines met 0.78e-6 mm apart kept a wall in two faces where the design
// has one.
//
// Two boxes, [0, 10] and [10, 20] along x, the second only 8 deep and its
// front 0.78e-6 mm behind the first's, fused with a fuzzy value of 1e-6 mm
// so that they share their corner's edge: the tops, the bottoms and the
// fronts are each two faces on one plane (the fronts within 0.78e-6 mm).

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"

using namespace mitcad::geometry;

namespace {

constexpr double kApart = 0.78e-6;
const char* const kFirst = "F1:side(c1[c4,c2])";
const char* const kSecond = "F1:side(c5[c2,c6])";

gp_Pnt centre(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass();
}

double area(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

// The fused boxes, each face named B:f<k>, the fronts as the walls of two
// lines of a sketch.
ShapePtr two_boxes() {
  const TopoDS_Shape a = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(10, 10, 10)).Shape();
  const TopoDS_Shape b = BRepPrimAPI_MakeBox(gp_Pnt(10, kApart, 0), gp_Pnt(20, 8, 10)).Shape();
  BRepAlgoAPI_Fuse fuse;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(a);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(b);
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  fuse.SetFuzzyValue(1.0e-6);
  fuse.Build();
  CHECK(fuse.IsDone() && !fuse.HasErrors());
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(fuse.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    std::string name = "B:f" + std::to_string(k++);
    const gp_Pnt at = centre(it.Current());
    if (std::abs(at.Y()) < 1.0e-5 && std::abs(at.X() - 5.0) < 1.0e-5) {
      name = kFirst;
    } else if (std::abs(at.Y()) < 1.0e-5 && std::abs(at.X() - 15.0) < 1.0e-5) {
      name = kSecond;
    }
    names.push_back({it.Current(), {name}});
  }
  return std::make_shared<Shape>(fuse.Shape(), names);
}

// The join's trace on (MITCAD_IMPORT_TRACE, read once, at the join's first
// call): where the join is refused, the test's log then holds what the
// checker found on the joined face and its pieces' edges in full
// precision.
void trace_the_join() {
#ifdef _WIN32
  _putenv_s("MITCAD_IMPORT_TRACE", "1");
#else
  setenv("MITCAD_IMPORT_TRACE", "1", 1);
#endif
}

void test_planes_a_hair_apart_are_joined() {
  trace_the_join();
  const ShapePtr body = two_boxes();
  // The fronts are two faces, each with its name.
  CHECK(body->find_faces(kFirst).size() == 1);
  CHECK(body->find_faces(kSecond).size() == 1);
  CHECK(body->find_faces(kFirst) != body->find_faces(kSecond));
  // (The fronts' edges as the fuse left them: their ends and tolerances.)
  for (const char* name : {kFirst, kSecond}) {
    for (const int f : body->find_faces(name)) {
      for (TopExp_Explorer x(body->face(f), TopAbs_EDGE); x.More(); x.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
        const gp_Pnt p = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
        const gp_Pnt q = BRep_Tool::Pnt(TopExp::LastVertex(edge));
        std::printf("%s edge (%.9g, %.9g, %.9g) to (%.9g, %.9g, %.9g) tolerance %.3g, vertices %.3g, %.3g\n", name,
                    p.X(), p.Y(), p.Z(), q.X(), q.Y(), q.Z(), BRep_Tool::Tolerance(edge),
                    BRep_Tool::Tolerance(TopExp::FirstVertex(edge)), BRep_Tool::Tolerance(TopExp::LastVertex(edge)));
      }
    }
  }
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  std::printf("join planes a hair apart: %d faces (before: %d)\n", joined->face_count(), body->face_count());
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  // The fronts one face, of both boxes' fronts' area.
  const std::vector<int> front = joined->find_faces(kFirst);
  CHECK(front.size() == 1);
  CHECK(front == joined->find_faces(kSecond));
  if (front.size() == 1) {
    CHECK_NEAR_TOL(area(joined->face(front.front())), 200.0, 1e-6);
  }
}

} // namespace

MITCAD_BUNDLED_TEST(join_planes_a_hair_apart) {
  test::guarded("planes_a_hair_apart_are_joined", test_planes_a_hair_apart_are_joined);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("two planar pieces a hair apart join into one valid face: ok\n");
  return 0;
}
