// SPDX-License-Identifier: MIT
// Two triangular prisms joined onto a block, their outer sides flush with
// the block's, their shared corner on the block's end face (mitcad#4111,
// GitHub mitcad/Mitcad#1431), and the rounding and bevel of the inner
// triangle's floor edges and its corner edge.
//
// The block x 0..80, y 0..60, z 0..20 (F1). On its top a sketch of two
// right triangles that share the corner (0, 30): the back one (0, 30),
// (80, 60), (0, 60), the front one (0, 30), (0, 0), (80, 0), extruded 20
// up and joined (F2). Between their long sides lies the inner triangle
// (0, 30), (80, 60), (80, 0) on the block's top, open to the right end;
// the walls along its two long sides meet in the corner line x 0, y 30,
// z 20..40, which lies on the end face x = 0: the body touches itself along
// that line (the end face on one side, the walls' corner on the other).
//
// OCCT's merge after the join left the end face as three faces (the
// block's end and the prisms' ends), the block's top edge between them,
// because the corner line is an edge of four faces. The end face is one
// face now, the corner line inside it as an internal edge bounding the
// walls: one face per plane. The fillet of the floor edges along the walls
// and the corner edge (5, Figure 3 of the report: the two floor roundings
// and the corner rounding meeting in a ball corner) failed with the
// kernel's raw "ChFi3d_Builder:only 2 faces" (the corner line an edge of
// more than two faces); it and the bevel of 5 of the same edges build
// valid closed solids, a face named after each picked edge, the material
// added exactly that of the roundings or bevels and their corner, and the
// end face stays one face.
//
// Run with `--probe` it prints the body's faces by plane, its internal
// edges and, for each dressup, its notes.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <optional>
#include <string>
#include <tuple>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

bool g_probe = false;

constexpr double kSize = 5.0;
// The block and the two prisms (each half of 80 by 60, 20 high).
constexpr double kVolume = 80.0 * 60.0 * 20.0 + 80.0 * 60.0 * 20.0 / 2.0;

Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

Region region(const std::string& name, const std::vector<Segment>& segments) {
  Region r;
  r.name = name;
  Loop loop;
  loop.segments = segments;
  r.loops.push_back(loop);
  return r;
}

ShapePtr block() {
  ExtrudeSpec spec;
  spec.feature = "F1";
  spec.frame = Frame();
  spec.direction = gp_Dir(0, 0, 1);
  spec.regions = {region("r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}",
                         {line("c1[c4,c2]", 0, 0, 80, 0), line("c2[c1,c3]", 80, 0, 80, 60),
                          line("c3[c2,c4]", 80, 60, 0, 60), line("c4[c3,c1]", 0, 60, 0, 0)})};
  spec.start = 0.0;
  spec.end = 20.0;
  return extrude(spec);
}

// The two triangles on the block's top, extruded 20 up as one feature.
ShapePtr prisms() {
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.frame.origin = gp_Pnt(0, 0, 20);
  spec.regions = {region("r{c5[c7,c6],c6[c5,c7],c7[c6,c5]}",
                         {line("c5[c7,c6]", 0, 30, 80, 60), line("c6[c5,c7]", 80, 60, 0, 60),
                          line("c7[c6,c5]", 0, 60, 0, 30)}),
                  region("r{c8[c10,c9],c9[c8,c10],c10[c9,c8]}",
                         {line("c8[c10,c9]", 0, 30, 0, 0), line("c9[c8,c10]", 0, 0, 80, 0),
                          line("c10[c9,c8]", 80, 0, 0, 30)})};
  spec.side1.distance = 20.0;
  return extrude_feature(spec);
}

ShapePtr joined_body() {
  const ShapePtr base = block();
  const ShapePtr tool = prisms();
  const BooleanResult joined = boolean(BooleanOp::Join, {base.get()}, *tool);
  CHECK(joined.pieces.size() == 1);
  return joined.pieces.empty() ? nullptr : joined.pieces.front().shape;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

bool closed_solid(const TopoDS_Shape& shape) {
  if (shape.IsNull() || count(shape, TopAbs_SOLID) != 1) {
    return false;
  }
  for (TopExp_Explorer shell(shape, TopAbs_SHELL); shell.More(); shell.Next()) {
    if (!BRep_Tool::IsClosed(shell.Current())) {
      return false;
    }
  }
  return BRepCheck_Analyzer(shape).IsValid();
}

using PlaneKey = std::tuple<long, long, long, long>;

// A planar face's plane as the body uses it (outward normal and offset,
// rounded); none for another surface.
std::optional<PlaneKey> plane_of(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Plane) {
    return std::nullopt;
  }
  const gp_Pln plane = surface.Plane();
  gp_Dir n = plane.Axis().Direction();
  if (face.Orientation() == TopAbs_REVERSED) {
    n.Reverse();
  }
  const double d = gp_Vec(plane.Location().XYZ()).Dot(gp_Vec(n));
  return std::make_tuple(std::lround(n.X() * 1e6), std::lround(n.Y() * 1e6), std::lround(n.Z() * 1e6),
                         std::lround(d * 1e4));
}

// The edges between two faces of one plane facing the same way (a plane
// left in pieces): none where each plane's faces are one face, or pieces
// that touch at a point only (the prisms' tops).
int planes_in_pieces(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edge_faces;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, edge_faces);
  int split = 0;
  for (int i = 1; i <= edge_faces.Extent(); ++i) {
    std::vector<PlaneKey> planes;
    for (const TopoDS_Shape& face : edge_faces.FindFromIndex(i)) {
      // (A face holding the edge inside it does not bound it.)
      bool bounds = false;
      for (TopExp_Explorer e(face, TopAbs_EDGE); e.More() && !bounds; e.Next()) {
        bounds = e.Current().IsSame(edge_faces.FindKey(i)) && e.Current().Orientation() != TopAbs_INTERNAL;
      }
      if (const std::optional<PlaneKey> plane = plane_of(TopoDS::Face(face)); plane && bounds) {
        planes.push_back(*plane);
      }
    }
    std::sort(planes.begin(), planes.end());
    if (std::adjacent_find(planes.begin(), planes.end()) == planes.end()) {
      continue;
    }
    ++split;
    if (g_probe) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(edge_faces.FindKey(i)));
      const gp_Pnt a = curve.Value(curve.FirstParameter());
      const gp_Pnt b = curve.Value(curve.LastParameter());
      std::printf("  edge between faces of one plane (%.4f, %.4f, %.4f) - (%.4f, %.4f, %.4f)\n", a.X(), a.Y(),
                  a.Z(), b.X(), b.Y(), b.Z());
    }
  }
  return split;
}

// Internal edges (occurrences) of the shape's faces.
int internal_edges(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      if (e.Current().Orientation() == TopAbs_INTERNAL) {
        ++n;
        if (g_probe) {
          const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
          const gp_Pnt a = curve.Value(curve.FirstParameter());
          const gp_Pnt b = curve.Value(curve.LastParameter());
          std::printf("  internal edge (%.4f, %.4f, %.4f) - (%.4f, %.4f, %.4f)\n", a.X(), a.Y(), a.Z(), b.X(), b.Y(),
                      b.Z());
        }
      }
    }
  }
  return n;
}

// The body's straight edge from a to b (either way), by index; -1 for none.
int edge_between(const Shape& body, const gp_Pnt& a, const gp_Pnt& b) {
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(body.edge(e));
    if (curve.GetType() != GeomAbs_Line) {
      continue;
    }
    const gp_Pnt p = curve.Value(curve.FirstParameter());
    const gp_Pnt q = curve.Value(curve.LastParameter());
    if ((p.Distance(a) < 1e-6 && q.Distance(b) < 1e-6) || (p.Distance(b) < 1e-6 && q.Distance(a) < 1e-6)) {
      return e;
    }
  }
  return -1;
}

// The floor edges along the walls and the walls' corner edge.
std::vector<std::string> inner_edges(const Shape& body) {
  const gp_Pnt corner(0, 30, 20);
  std::vector<std::string> names;
  for (const gp_Pnt& far : {gp_Pnt(80, 60, 20), gp_Pnt(80, 0, 20), gp_Pnt(0, 30, 40)}) {
    const int e = edge_between(body, corner, far);
    CHECK(e >= 0);
    if (e >= 0) {
      names.push_back(body.edge_name(e));
    }
  }
  return names;
}

// The material the dressups of kSize add, exact. The inner triangle is
// symmetric about y = 30: the walls stand at the angle b = atan(30 / 80) to
// that line on either side, in plan. In the plan of one wall, d off it, a
// line along the wall runs from the middle line to the right end x = 80,
// 80 / cos b - d / (sin b cos b) long.
double wall_angle() { return std::atan2(30.0, 80.0); }

// Both floor edges rounded, the corner edge left: the two cylinders cross
// over the middle line. The rounding is s - sqrt(s^2 - (s - d)^2) high at d
// off its wall; its area is s^2 (1 - pi / 4), its moment about the wall
// s^3 (5 / 6 - pi / 4).
double floor_rounding_adds() {
  const double b = wall_angle();
  const double s = kSize;
  return 2.0 * (80.0 / std::cos(b) * s * s * (1.0 - kPi / 4.0) -
                s * s * s * (5.0 / 6.0 - kPi / 4.0) / (std::sin(b) * std::cos(b)));
}

// The corner edge rounded too: the ball at rest touches the walls s / tan b
// along them from the corner. Beyond, the two floor roundings, ended by the
// plane x = 80; under its centre, the corner's kite in plan less the ball's
// lune; above it, up to the walls' top at 20, the kite less the sector.
double corner_rounding_adds() {
  const double b = wall_angle();
  const double s = kSize;
  const double along = s / std::tan(b);
  const double beyond = 2.0 * ((80.0 / std::cos(b) - along) * s * s * (1.0 - kPi / 4.0) -
                               std::tan(b) * s * s * s * (5.0 / 6.0 - kPi / 4.0));
  const double lune = (kPi - 2.0 * b) * s * s * s / 3.0;
  const double column = (s * along - (kPi / 2.0 - b) * s * s) * (20.0 - s);
  return beyond + (s * along * s - lune) + column;
}

// All three edges bevelled. The bevels' lines meet in three points: P on the
// floor's middle line, s / tan b along either wall, and Q1 and Q2 on the
// walls, s along them and s high. With the plane P Q1 Q2 for the corner: at
// the height z the floor's bevels are a = s - z wide, crossing on the middle
// line, and the plane adds a triangle of z^2 sin b cos b past the crossing;
// above s the corner's bevel is the triangle of two sides s.
//
// The kernel's corner face (the corner type `chamfer`) is that plane only
// where the points leave nearly a triangle
// (ChFi3d_ChBuilder::PerformThreeCorner). Here it cuts the second floor
// bevel square across at P, up to R on its wall, s / tan b along and s high,
// and fills P Q1 Q2 R, four straight sides not in one plane, with a patch.
// The patch halves the tetrahedron P Q1 Q2 R, which the plane and the
// bevel's own triangle P Q2 R leave out: its base Q1 Q2 R, at the height s,
// is s / tan b - s along the wall by 2 s sin b cos b across, halved, its
// height s. (Either floor bevel may be the one cut: the body is symmetric.)
double corner_bevel_adds() {
  const double b = wall_angle();
  const double s = kSize;
  const double steep = std::sin(b) * std::cos(b);
  const double floor = 2.0 * (80.0 / std::cos(b) * s * s / 2.0 - s * s * s / 6.0 / steep);
  const double plane = floor + steep * s * s * s / 3.0 + steep * s * s * (20.0 - s);
  const double tetrahedron = (s / std::tan(b) - s) * (2.0 * s * steep) / 2.0 * s / 3.0;
  return plane + tetrahedron / 2.0;
}

// The dressup `F3:<kind>` of the edges: one valid closed solid that has
// gained `expected`, with a face named after each picked edge, one face a
// plane, and `lines` internal edges (the walls' corner line where it still
// touches the end face).
void report(const char* what, const ShapePtr& made, double before, const char* kind,
            const std::vector<std::string>& edges, double expected, int lines) {
  const TopoDS_Shape& shape = made->occt();
  const bool closed = closed_solid(shape);
  const double added = volume_of(shape) - before;
  const int internal = internal_edges(shape);
  std::printf("%s: closed valid solid %d, faces %d, added %.6f (expected %.6f), internal edges %d\n", what,
              closed ? 1 : 0, count(shape, TopAbs_FACE), added, expected, internal);
  if (g_probe) {
    for (const std::string& note : made->notes()) {
      std::printf("  note: %s\n", note.c_str());
    }
    for (const std::string& info : made->infos()) {
      std::printf("  info: %s\n", info.c_str());
    }
  }
  CHECK(closed);
  CHECK_NEAR_TOL(added, expected, 1e-4);
  CHECK(edges.size() >= 2);
  for (const std::string& edge : edges) {
    const std::string name = std::string("F3:") + kind + "(" + edge + ")";
    bool named = false;
    for (int f = 0; f < made->face_count(); ++f) {
      const NameList& names = made->face_names(f);
      named = named || std::find(names.begin(), names.end(), name) != names.end();
    }
    if (!named) {
      std::fprintf(stderr, "%s: no face named %s\n", what, name.c_str());
    }
    CHECK(named);
  }
  CHECK(planes_in_pieces(shape) == 0);
  CHECK(internal == lines);
}

void test_flush_prisms_joined_one_face_per_plane() {
  const ShapePtr body = joined_body();
  if (!body) {
    return;
  }
  const TopoDS_Shape& shape = body->occt();
  if (g_probe) {
    std::printf("joined: closed valid solid %d, faces %d, volume %.6f\n", closed_solid(shape) ? 1 : 0,
                count(shape, TopAbs_FACE), volume_of(shape));
  }
  CHECK(closed_solid(shape));
  CHECK(std::abs(volume_of(shape) - kVolume) < 1e-6 * kVolume);
  CHECK(planes_in_pieces(shape) == 0);
  // (The corner line inside the end face.)
  CHECK(internal_edges(shape) == 1);
  CHECK(edge_between(*body, gp_Pnt(0, 30, 20), gp_Pnt(0, 30, 40)) >= 0);
  // (No edge along the block's top on the end face, nor on the flush
  // sides.)
  CHECK(edge_between(*body, gp_Pnt(0, 0, 20), gp_Pnt(0, 30, 20)) < 0);
  CHECK(edge_between(*body, gp_Pnt(0, 30, 20), gp_Pnt(0, 60, 20)) < 0);
  CHECK(edge_between(*body, gp_Pnt(0, 0, 20), gp_Pnt(80, 0, 20)) < 0);
  CHECK(edge_between(*body, gp_Pnt(0, 60, 20), gp_Pnt(80, 60, 20)) < 0);
}

void test_inner_corner_rounded() {
  const ShapePtr body = joined_body();
  if (!body) {
    return;
  }
  const double before = volume_of(body->occt());
  FilletSet set;
  set.edges = inner_edges(*body);
  set.radius = kSize;
  try {
    report("fillet", fillet("F3", *body, {set}), before, "fillet", set.edges, corner_rounding_adds(), 0);
  } catch (const std::exception& error) {
    std::printf("fillet failed: %s\n", error.what());
    CHECK(false);
    CHECK(std::strstr(error_message(error.what()).c_str(), "ChFi3d_") == nullptr);
  }
}

void test_inner_corner_bevelled() {
  const ShapePtr body = joined_body();
  if (!body) {
    return;
  }
  const double before = volume_of(body->occt());
  ChamferSet set;
  set.edges = inner_edges(*body);
  set.spec.type = ChamferType::EqualDistance;
  set.spec.distance = kSize;
  try {
    report("chamfer", chamfer("F3", *body, {set}), before, "chamfer", set.edges, corner_bevel_adds(), 0);
  } catch (const std::exception& error) {
    std::printf("chamfer failed: %s\n", error.what());
    CHECK(false);
    CHECK(std::strstr(error_message(error.what()).c_str(), "ChFi3d_") == nullptr);
  }
}

// The floor edges alone: the corner edge's line touches the end face still
// above the roundings, and goes back into it.
void test_floor_edges_rounded() {
  const ShapePtr body = joined_body();
  if (!body) {
    return;
  }
  const double before = volume_of(body->occt());
  FilletSet set;
  std::vector<std::string> edges = inner_edges(*body);
  if (edges.size() == 3) {
    edges.pop_back();
  }
  set.edges = edges;
  set.radius = kSize;
  try {
    report("fillet of the floor edges", fillet("F3", *body, {set}), before, "fillet", set.edges,
           floor_rounding_adds(), 1);
  } catch (const std::exception& error) {
    std::printf("fillet of the floor edges failed: %s\n", error.what());
    CHECK(false);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST_ARGS(fillet_touching_walls) {
  for (int i = 1; i < argc; ++i) {
    if (std::strcmp(argv[i], "--probe") == 0) {
      test::g_probe = true;
    }
  }
  test::guarded("test_flush_prisms_joined_one_face_per_plane", test::test_flush_prisms_joined_one_face_per_plane);
  test::guarded("test_inner_corner_rounded", test::test_inner_corner_rounded);
  test::guarded("test_inner_corner_bevelled", test::test_inner_corner_bevelled);
  test::guarded("test_floor_edges_rounded", test::test_floor_edges_rounded);
  if (test::failures == 0) {
    std::puts("test_fillet_touching_walls: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
