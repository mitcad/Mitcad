// SPDX-License-Identifier: MIT
// Boxes over the trimmed faces, not their surfaces' parameter rectangles
// (mitcad#2020).
//
// Synthetic faces on a degree-2 Bezier surface whose x and y are its
// parameters u and v (so a face's extent in x and y is its parameter
// domain's), with known extents:
// - a triangle in a corner of the surface's square on z = u^2 + v^2: the
//   surface beyond the triangle's long side rises higher than the face,
//   its extremes all lie on the boundary; also with the face flagged as
//   its surface's natural restriction, where OCCT's optimal box is that of
//   the whole surface;
// - a diamond on the cap z = 4u(1-u) + 4v(1-v): its top (2 at the centre)
//   lies inside the face, above every edge; also moved by a location.
// Each is boxed by trimmed_face_box, trimmed_box, bounding_box and
// face_bounding_boxes, within 1e-6 of the exact extent.
//
// A planar face of 120 edges (a gear's outline) on a tilted plane: a
// ruled face, boxed by its boundary without a search inside it, which on
// such a face took seconds (0.66.0-rc1); within 1e-6 of its corners'
// extent and in well under a second.
//
// Faces of 120 edges that are not ruled (mitcad#2023), outlined by a gear
// of 60 teeth in their parameters: on the cap above, around its top (z = 2
// inside the face, every other extreme at the gear's corners); on a torus
// (radii 20 and 5) turned about a slanted axis, around its top circle,
// against a reference from dense samples of the boundary and of the
// interior. Each boxed within 1e-6 (the torus within 1e-5, its reference's
// own error) and in a quarter of a second at most: the search inside such
// a face classified each point against every edge and took seconds.
//
// The case `fillet-corner-walk-over-vertex` of MITCAD_GEOMETRY_CASES (the
// reported bent guide's body before its rounding at bend radii 24 and 30,
// see test_fillet_corner_walk_over_vertex.cpp): the body itself and the
// body with the rib's sloped edge 1 degree from the bend's end rounded by
// 0.5 (whose corner is a plate, trimmed from a larger surface). The box
// must hold every node of triangulations of a copy and reach no more than
// 1e-3 past them on any side: the trimmed extent within 1e-3 mm. The
// triangulation is fine (deflection 2e-4) on the faces that come within
// 0.1 of a side of a coarse one's (deflection 1e-2) nodes, the only faces
// that can hold an extreme; the coarse nodes of the others count too. OCCT's
// optimal box is printed beside it.
//
// The time (mitcad#4292): the test took 100 to 280 s of its 300 s limit in
// the bundle checks while its synthetic, ruled and many-edged faces take
// well under a second together and the case's rounding well under a second
// (geometry.fillet_corner_walk_over_vertex rounds both bodies in 0.3 to
// 1.2 s). The rest is the case's four bodies, whose boxes are those of
// analytic faces and one rounding; its run took half a gigabyte of memory,
// the fine triangulation of every face of all four (156 s of 157 in one
// check). Only the faces near a side get it now, and each such face once:
// the rounded body takes the fine nodes of the faces the rounding keeps
// (the same faces) from its body's. Each step prints its time.

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepLib.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_Shape.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Triangulation.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/trimmed_box.hpp"
#include "bundled_test.hpp"
#include "test_time_scale.hpp"

namespace {

using mitcad::geometry::BoundingBox;
using mitcad::geometry::Shape;

int failures = 0;

void check(bool ok, const std::string& what) {
  if (!ok) {
    std::fprintf(stderr, "check failed: %s\n", what.c_str());
    ++failures;
  }
}

// xmin, ymin, zmin, xmax, ymax, zmax.
using Sides = std::array<double, 6>;

const char* const kSideNames[6] = {"xmin", "ymin", "zmin", "xmax", "ymax", "zmax"};

Sides sides_of(const Bnd_Box& box) {
  Sides s{};
  box.Get(s[0], s[1], s[2], s[3], s[4], s[5]);
  return s;
}

Sides sides_of(const BoundingBox& box) {
  return {box.min.X(), box.min.Y(), box.min.Z(), box.max.X(), box.max.Y(), box.max.Z()};
}

void print_sides(const char* name, const Sides& s) {
  std::printf("  %-28s x [%.6f, %.6f] y [%.6f, %.6f] z [%.6f, %.6f]\n", name, s[0], s[3], s[1], s[4], s[2], s[5]);
}

void check_near(const Sides& got, const Sides& want, double tolerance, const std::string& what) {
  for (std::size_t k = 0; k < 6; ++k) {
    check(std::abs(got[k] - want[k]) <= tolerance,
          what + ": " + kSideNames[k] + " " + std::to_string(got[k]) + ", not " + std::to_string(want[k]));
  }
}

// The degree-2 Bezier surface x = u, y = v, z = a(u) + a(v), where a is
// the quadratic with Bernstein coefficients `a` on [0, 1].
occ::handle<Geom_BezierSurface> surface(const std::array<double, 3>& a) {
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, 3);
  for (int i = 0; i < 3; ++i) {
    for (int j = 0; j < 3; ++j) {
      poles.SetValue(i + 1, j + 1,
                     gp_Pnt(0.5 * i, 0.5 * j, a[static_cast<std::size_t>(i)] + a[static_cast<std::size_t>(j)]));
    }
  }
  return new Geom_BezierSurface(poles);
}

// The face of `s` within the polygon of parameter points `corners`
// (counter-clockwise), its edges' curves in space built from their
// parameter lines.
TopoDS_Face polygon_face(const occ::handle<Geom_Surface>& s, const std::vector<gp_Pnt2d>& corners) {
  BRepBuilderAPI_MakeWire wire;
  for (std::size_t k = 0; k < corners.size(); ++k) {
    const gp_Pnt2d& a = corners[k];
    const gp_Pnt2d& b = corners[(k + 1) % corners.size()];
    const occ::handle<Geom2d_Line> line = new Geom2d_Line(a, gp_Dir2d(b.XY() - a.XY()));
    wire.Add(BRepBuilderAPI_MakeEdge(line, s, 0.0, a.Distance(b)).Edge());
  }
  TopoDS_Face face = BRepBuilderAPI_MakeFace(s, wire.Wire(), true).Face();
  BRepLib::BuildCurves3d(face, 1.0e-7, GeomAbs_C1, 14, 0);
  return face;
}

// Every box of `face` within `tolerance` of `want`.
void check_face(const char* name, const TopoDS_Face& face, const Sides& want, double tolerance = 1e-6) {
  std::printf("%s\n", name);
  Bnd_Box occt;
  BRepBndLib::AddOptimal(face, occt, false, false);
  print_sides("OCCT's optimal box", sides_of(occt));
  const Sides trimmed = sides_of(mitcad::geometry::trimmed_face_box(face));
  print_sides("the trimmed face's box", trimmed);
  print_sides("its extent", want);
  check_near(trimmed, want, tolerance, std::string(name) + ", trimmed_face_box");
  check_near(sides_of(mitcad::geometry::trimmed_box(face)), want, tolerance, std::string(name) + ", trimmed_box");
  const Shape shape(face);
  check_near(sides_of(mitcad::geometry::bounding_box(shape)), want, tolerance, std::string(name) + ", bounding_box");
  const std::vector<BoundingBox> boxes = mitcad::geometry::face_bounding_boxes(shape, {0});
  check(boxes.size() == 1 && !boxes[0].empty, std::string(name) + ": one face box");
  if (boxes.size() == 1 && !boxes[0].empty) {
    check_near(sides_of(boxes[0]), want, tolerance, std::string(name) + ", face_bounding_boxes");
  }
}

void test_synthetic() {
  // z = u^2 + v^2: its extremes on the triangle are at the corners; the
  // surface's square reaches z = 2 at (1, 1), its parameter rectangle
  // [0, 0.5]^2 z = 0.5 at (0.5, 0.5).
  const occ::handle<Geom_BezierSurface> bowl = surface({0.0, 0.0, 1.0});
  const TopoDS_Face triangle = polygon_face(bowl, {gp_Pnt2d(0, 0), gp_Pnt2d(0.5, 0), gp_Pnt2d(0, 0.5)});
  const Sides corner = {0.0, 0.0, 0.0, 0.5, 0.5, 0.25};
  check_face("a triangle in the corner of a bowl", triangle, corner);
  // Flagged as its surface's natural restriction: OCCT boxes the whole
  // surface.
  TopoDS_Face flagged = triangle;
  BRep_Builder().NaturalRestriction(flagged, true);
  check_face("the triangle flagged as its surface's natural restriction", flagged, corner);

  // z = 4u(1-u) + 4v(1-v): its top 2 at the diamond's centre; its lowest
  // 1.19 at the diamond's corners.
  const occ::handle<Geom_BezierSurface> cap = surface({0.0, 2.0, 0.0});
  const TopoDS_Face diamond =
      polygon_face(cap, {gp_Pnt2d(0.5, 0.05), gp_Pnt2d(0.95, 0.5), gp_Pnt2d(0.5, 0.95), gp_Pnt2d(0.05, 0.5)});
  check_face("a diamond around the top of a cap", diamond, {0.05, 0.05, 1.19, 0.95, 0.95, 2.0});
  gp_Trsf move;
  move.SetTranslation(gp_Vec(10.0, -20.0, 5.0));
  const TopoDS_Face moved = TopoDS::Face(diamond.Moved(TopLoc_Location(move)));
  check_face("the diamond moved", moved, {10.05, -19.95, 6.19, 10.95, -19.05, 7.0});
}

void test_ruled() {
  // 60 teeth: corners alternately at radius 20 and 22, the plane turned
  // 30 degrees about a slanted axis, so that its surface's parameter box
  // reaches past the outline.
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(1, 2, 3)), 30.0 * M_PI / 180.0);
  BRepBuilderAPI_MakePolygon polygon;
  Sides want = {1e100, 1e100, 1e100, -1e100, -1e100, -1e100};
  for (int k = 0; k < 120; ++k) {
    const double radius = k % 2 == 0 ? 20.0 : 22.0;
    const double angle = 2.0 * M_PI * k / 120.0;
    const gp_Pnt p = gp_Pnt(radius * std::cos(angle), radius * std::sin(angle), 5.0).Transformed(turn);
    polygon.Add(p);
    for (int axis = 0; axis < 3; ++axis) {
      const auto a = static_cast<std::size_t>(axis);
      want[a] = std::min(want[a], p.Coord(axis + 1));
      want[a + 3] = std::max(want[a + 3], p.Coord(axis + 1));
    }
  }
  polygon.Close();
  const TopoDS_Face gear = BRepBuilderAPI_MakeFace(polygon.Wire(), true).Face();
  const auto start = std::chrono::steady_clock::now();
  check_face("a gear's outline on a tilted plane", gear, want);
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("  boxed four ways in %.3f s\n", seconds);
  check(mitcad::test_time::within(seconds, 1.0, "boxing the gear's outline four ways"),
        "the gear's outline boxed in under a second (times the time scale)");
}

// A gear of 60 teeth around `centre` in parameters: 120 corners
// alternately at `inner` and `outer` from it, counter-clockwise.
std::vector<gp_Pnt2d> gear(const gp_Pnt2d& centre, double inner, double outer) {
  std::vector<gp_Pnt2d> corners;
  for (int k = 0; k < 120; ++k) {
    const double radius = k % 2 == 0 ? outer : inner;
    const double angle = 2.0 * M_PI * k / 120.0;
    corners.emplace_back(centre.X() + radius * std::cos(angle), centre.Y() + radius * std::sin(angle));
  }
  return corners;
}

// Whether the parameter point lies inside the polygon (even-odd).
bool in_polygon(const std::vector<gp_Pnt2d>& corners, double u, double v) {
  bool in = false;
  for (std::size_t k = 0; k < corners.size(); ++k) {
    const gp_Pnt2d& a = corners[k];
    const gp_Pnt2d& b = corners[(k + 1) % corners.size()];
    if ((a.Y() > v) != (b.Y() > v) && a.X() + (v - a.Y()) * (b.X() - a.X()) / (b.Y() - a.Y()) > u) {
      in = !in;
    }
  }
  return in;
}

void widen(Sides& sides, const gp_Pnt& p) {
  for (std::size_t a = 0; a < 3; ++a) {
    const double c = p.Coord(static_cast<int>(a) + 1);
    sides[a] = std::min(sides[a], c);
    sides[a + 3] = std::max(sides[a + 3], c);
  }
}

// The extent of the face of `s` within the polygon `corners`, placed by
// `place`, from samples: 400 along each side, a 200 x 200 grid over the
// polygon's parameter box and, around the grid point best on each side, a
// finer grid of 101 x 101 over three of its cells.
Sides sampled_extent(const occ::handle<Geom_Surface>& s, const std::vector<gp_Pnt2d>& corners, const gp_Trsf& place) {
  Sides want = {1e100, 1e100, 1e100, -1e100, -1e100, -1e100};
  double u0 = 1e100;
  double u1 = -1e100;
  double v0 = 1e100;
  double v1 = -1e100;
  for (std::size_t k = 0; k < corners.size(); ++k) {
    const gp_Pnt2d& a = corners[k];
    const gp_Pnt2d& b = corners[(k + 1) % corners.size()];
    for (int i = 0; i <= 400; ++i) {
      const double t = i / 400.0;
      widen(want, s->Value(a.X() + t * (b.X() - a.X()), a.Y() + t * (b.Y() - a.Y())).Transformed(place));
    }
    u0 = std::min(u0, a.X());
    u1 = std::max(u1, a.X());
    v0 = std::min(v0, a.Y());
    v1 = std::max(v1, a.Y());
  }
  const int n = 200;
  const double du = (u1 - u0) / n;
  const double dv = (v1 - v0) / n;
  std::array<gp_Pnt2d, 6> best;
  Sides top = {1e100, 1e100, 1e100, -1e100, -1e100, -1e100};
  for (int i = 0; i <= n; ++i) {
    for (int j = 0; j <= n; ++j) {
      const double u = u0 + i * du;
      const double v = v0 + j * dv;
      if (!in_polygon(corners, u, v)) {
        continue;
      }
      const gp_Pnt p = s->Value(u, v).Transformed(place);
      for (std::size_t a = 0; a < 3; ++a) {
        const double c = p.Coord(static_cast<int>(a) + 1);
        if (c < top[a]) {
          top[a] = c;
          best[a] = gp_Pnt2d(u, v);
        }
        if (c > top[a + 3]) {
          top[a + 3] = c;
          best[a + 3] = gp_Pnt2d(u, v);
        }
      }
    }
  }
  for (std::size_t side = 0; side < 6; ++side) {
    if (std::abs(top[side]) > 1e99) {
      continue;
    }
    for (int i = 0; i <= 100; ++i) {
      for (int j = 0; j <= 100; ++j) {
        const double u = best[side].X() + (i / 100.0 - 0.5) * 3.0 * du;
        const double v = best[side].Y() + (j / 100.0 - 0.5) * 3.0 * dv;
        if (in_polygon(corners, u, v)) {
          widen(want, s->Value(u, v).Transformed(place));
        }
      }
    }
  }
  return want;
}

// trimmed_face_box on `face`, timed: at most a quarter of a second (times
// the time scale of a slower machine, mitcad#2683).
void check_time(const char* name, const TopoDS_Face& face) {
  const auto start = std::chrono::steady_clock::now();
  const Bnd_Box box = mitcad::geometry::trimmed_face_box(face);
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("  %s boxed in %.3f s\n", name, seconds);
  check(!box.IsVoid(), std::string(name) + ": a box");
  check(mitcad::test_time::within(seconds, 0.25, std::string("boxing ") + name),
        std::string(name) + " boxed in a quarter of a second at most (times the time scale)");
}

void test_many_edges() {
  // The cap z = 4u(1-u) + 4v(1-v) = 2 - 4 r^2 (r from the centre): its top
  // 2 at the centre, inside the gear; its lowest at the outer corners.
  const occ::handle<Geom_BezierSurface> cap = surface({0.0, 2.0, 0.0});
  const std::vector<gp_Pnt2d> outline = gear(gp_Pnt2d(0.5, 0.5), 0.40, 0.44);
  const TopoDS_Face capped = polygon_face(cap, outline);
  Sides want = {1e100, 1e100, 1e100, -1e100, -1e100, -1e100};
  for (const gp_Pnt2d& corner : outline) {
    widen(want, cap->Value(corner.X(), corner.Y()));
  }
  want[5] = 2.0;
  check_time("a gear of 120 edges on a cap", capped);
  check_face("a gear of 120 edges on a cap", capped, want);

  // A torus about z, its top circle (v = pi/2, z = 5) inside the gear,
  // turned 30 degrees about a slanted axis by the face's location.
  const occ::handle<Geom_Surface> torus = new Geom_ToroidalSurface(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 20.0, 5.0);
  const std::vector<gp_Pnt2d> ring = gear(gp_Pnt2d(0.1, 0.5 * M_PI), 0.30, 0.33);
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(1, 2, 3)), 30.0 * M_PI / 180.0);
  const TopoDS_Face turned = TopoDS::Face(polygon_face(torus, ring).Moved(TopLoc_Location(turn)));
  check_time("a gear of 120 edges on a turned torus", turned);
  check_face("a gear of 120 edges on a turned torus", turned, sampled_extent(torus, ring, turn), 1e-5);
}

std::string cases_dir() {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  std::string out;
  if (_dupenv_s(&value, &length, "MITCAD_GEOMETRY_CASES") == 0 && value != nullptr) {
    out = value;
    std::free(value);
  }
  return out;
#else
  const char* value = std::getenv("MITCAD_GEOMETRY_CASES");
  return value != nullptr ? std::string(value) : std::string();
#endif
}

// The straight edge from the flat (z = 1.1) up to z = 2.2 whose lower end
// lies at `foot`, or a null edge.
TopoDS_Edge sloped_edge(const TopoDS_Shape& body, const gp_Pnt& foot) {
  for (TopExp_Explorer ex(body, TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge& e = TopoDS::Edge(ex.Current());
    const BRepAdaptor_Curve c(e);
    if (c.GetType() != GeomAbs_Line) {
      continue;
    }
    const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(e));
    const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(e));
    const gp_Pnt& low = a.Z() < b.Z() ? a : b;
    const gp_Pnt& high = a.Z() < b.Z() ? b : a;
    if (low.Distance(foot) < 1e-3 && std::abs(high.Z() - 2.2) < 1e-6) {
      return e;
    }
  }
  return TopoDS_Edge();
}

// The edge rounded with 0.5 by OCCT's fillet; a null shape when it fails.
TopoDS_Shape rounded(const TopoDS_Shape& body, const TopoDS_Edge& edge) {
  BRepFilletAPI_MakeFillet maker(body);
  maker.Add(0.5, edge);
  try {
    OCC_CATCH_SIGNALS
    maker.Build();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "fillet: %s\n", failure.what());
    return TopoDS_Shape();
  }
  return maker.IsDone() ? maker.Shape() : TopoDS_Shape();
}

// Runs one step and prints its time (mitcad#4292); an exception it throws
// counts as a failure.
template <class F>
void timed(const std::string& name, F&& f) {
  const auto start = std::chrono::steady_clock::now();
  try {
    f();
  } catch (const std::exception& error) {
    check(false, name + ": unexpected error: " + error.what());
  }
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("  %s: %.1f s\n", name.c_str(), seconds);
}

using FaceMap = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

// The boxes of the fine triangulation's nodes of the faces triangulated
// finely so far, by face (mitcad#4292): the rounding keeps 29 of the body's
// 34 faces as they are (the same faces, not copies), the costly tori that
// hold the extremes among them (13 and 6 s of the body's 19 s in OCCT's
// DRAW), and those are not triangulated again; the rounded body's 7 new
// faces took 0.5 s (bend-24) and 1.1 s (bend-30), the whole rounded body
// 12 and 15 s.
using FaceNodes = NCollection_DataMap<TopoDS_Shape, Bnd_Box, TopTools_ShapeMapHasher>;

// The deflection of the fine triangulation the boxes are checked against, of
// the coarse one that finds the faces it is needed on, and how near a side
// of the coarse nodes' box a face's coarse nodes must come to get it (ten
// times the coarse deflection: a face whose coarse nodes stay farther inside
// cannot reach that side).
constexpr double kFineDeflection = 2e-4;
constexpr double kCoarseDeflection = 1e-2;
constexpr double kNearSide = 0.1;

// The boxes of the nodes of each face of `shape` (in TopExp::MapShapes
// order) in a triangulation of a copy with the deflection `deflection`:
// points of the trimmed faces.
std::vector<Bnd_Box> face_node_boxes(const TopoDS_Shape& shape, double deflection) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape, true, false).Shape();
  const BRepMesh_IncrementalMesh mesh(copy, deflection, false, 0.2, true);
  check(mesh.IsDone(), "the copy is triangulated");
  FaceMap faces;
  TopExp::MapShapes(copy, TopAbs_FACE, faces);
  std::vector<Bnd_Box> boxes(static_cast<std::size_t>(faces.Extent()));
  for (int f = 1; f <= faces.Extent(); ++f) {
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> triangles = BRep_Tool::Triangulation(TopoDS::Face(faces(f)), location);
    check(!triangles.IsNull(), "every face is triangulated");
    if (triangles.IsNull()) {
      continue;
    }
    const gp_Trsf place = location.Transformation();
    Bnd_Box& box = boxes[static_cast<std::size_t>(f - 1)];
    for (int i = 1; i <= triangles->NbNodes(); ++i) {
      box.Add(triangles->Node(i).Transformed(place));
    }
  }
  return boxes;
}

// The box of points of the trimmed faces of `shape` from triangulations: the
// nodes of a coarse one of every face, and of a fine one (kFineDeflection)
// of each face that reaches within kNearSide of a side of the coarse nodes'
// box. Only those faces can hold the shape's extremes, so the sides are the
// fine triangulation's of the whole shape; the fine triangulation of every
// face of the case's four bodies took most of the test's minutes
// (mitcad#4292). A face in `known` keeps its fine nodes from there; the
// others' are added to it.
Sides mesh_nodes(const TopoDS_Shape& shape, FaceNodes& known) {
  FaceMap faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  const std::vector<Bnd_Box> coarse = face_node_boxes(shape, kCoarseDeflection);
  check(static_cast<int>(coarse.size()) == faces.Extent(), "the copy has the shape's faces");
  Bnd_Box all;
  for (const Bnd_Box& b : coarse) {
    all.Add(b);
  }
  if (all.IsVoid() || static_cast<int>(coarse.size()) != faces.Extent()) {
    check(false, "the coarse triangulation has nodes");
    return Sides{};
  }
  const Sides outer = sides_of(all);
  Bnd_Box box = all;
  int fine  = 0;
  int again = 0;
  for (int f = 1; f <= faces.Extent(); ++f) {
    const Bnd_Box& b = coarse[static_cast<std::size_t>(f - 1)];
    if (b.IsVoid()) {
      continue;
    }
    const Sides s = sides_of(b);
    bool close_to_side = false;
    for (std::size_t k = 0; k < 6 && !close_to_side; ++k) {
      close_to_side = (k < 3 ? s[k] - outer[k] : outer[k] - s[k]) <= kNearSide;
    }
    if (!close_to_side) {
      continue;
    }
    ++fine;
    if (!known.IsBound(faces(f))) {
      Bnd_Box nodes;
      for (const Bnd_Box& fb : face_node_boxes(faces(f), kFineDeflection)) {
        nodes.Add(fb);
      }
      known.Bind(faces(f), nodes);
      ++again;
    }
    box.Add(known.Find(faces(f)));
  }
  std::printf("  %d of %d faces fine (near a side), %d of them triangulated, the others' nodes as before\n", fine,
              faces.Extent(), again);
  return sides_of(box);
}

// The body's box holds the triangulation's nodes and reaches at most 1e-3
// past them.
void check_against_mesh(const std::string& name, const TopoDS_Shape& body, FaceNodes& known) {
  std::printf("%s\n", name.c_str());
  Bnd_Box occt;
  timed("OCCT's optimal box", [&] { BRepBndLib::AddOptimal(body, occt, false, false); });
  print_sides("OCCT's optimal box", sides_of(occt));
  const Shape shape(body);
  BoundingBox found;
  timed("the trimmed faces' box", [&] { found = mitcad::geometry::bounding_box(shape); });
  check(!found.empty, name + ": a box");
  if (found.empty) {
    return;
  }
  const Sides box = sides_of(found);
  print_sides("the trimmed faces' box", box);
  Sides nodes{};
  timed("a triangulation's nodes", [&] { nodes = mesh_nodes(body, known); });
  print_sides("a triangulation's nodes", nodes);
  for (std::size_t k = 0; k < 6; ++k) {
    // Outwards positive: past the nodes on this side.
    const double past = k < 3 ? nodes[k] - box[k] : box[k] - nodes[k];
    check(past >= -1e-6, name + ": the box holds the faces' points at " + kSideNames[k] + " (" +
                             std::to_string(past) + " past them)");
    check(past <= 1e-3, name + ": the box reaches " + std::to_string(past) + " past the faces' points at " +
                            kSideNames[k]);
  }
}

void test_case(const char* file, const gp_Pnt& foot) {
  const std::string dir = cases_dir();
  if (dir.empty()) {
    std::printf("%s: skipped (MITCAD_GEOMETRY_CASES is not set)\n", file);
    return;
  }
  TopoDS_Shape body;
  BRep_Builder builder;
  const std::string path = dir + "/fillet-corner-walk-over-vertex/" + file;
  bool read = false;
  timed(std::string(file) + " read", [&] { read = BRepTools::Read(body, path.c_str(), builder) && !body.IsNull(); });
  if (!read) {
    std::printf("%s: skipped (no case fillet-corner-walk-over-vertex)\n", file);
    return;
  }
  FaceNodes known;
  check_against_mesh(std::string(file) + ", the body", body, known);
  const TopoDS_Edge edge = sloped_edge(body, foot);
  check(!edge.IsNull(), std::string(file) + ": the rib's sloped edge is found");
  if (edge.IsNull()) {
    return;
  }
  TopoDS_Shape result;
  bool         valid = false;
  timed(std::string(file) + ", the rib's edge rounded", [&] { result = rounded(body, edge); });
  timed(std::string(file) + ", the rounding checked",
        [&] { valid = !result.IsNull() && BRepCheck_Analyzer(result).IsValid(); });
  if (!valid) {
    // The rounding is geometry.fillet_corner_walk_over_vertex's (OCCT port
    // patches 1801 and 1802); without it there is no corner plate to box.
    std::printf("%s: the rounding gave no valid body here: its box is not checked\n", file);
    return;
  }
  check_against_mesh(std::string(file) + ", the rib's edge rounded", result, known);
}

// A block of 5 x 5 x 5 curved faces, upright and tilted (mitcad#6594): the
// box is exactly the one all the faces' own boxes make, and with the block
// tilted only the faces near its corners are measured, not those inside.
void test_many_faces() {
  const TopoDS_Face one =
      polygon_face(surface({0.0, 0.3, 0.0}),
                   {gp_Pnt2d(0.2, 0.2), gp_Pnt2d(0.8, 0.2), gp_Pnt2d(0.8, 0.8), gp_Pnt2d(0.2, 0.8)});
  BRep_Builder builder;
  TopoDS_Compound block;
  builder.MakeCompound(block);
  int faces = 0;
  for (int i = 0; i < 5; ++i) {
    for (int j = 0; j < 5; ++j) {
      for (int k = 0; k < 5; ++k) {
        gp_Trsf place;
        place.SetTranslation(gp_Vec(1.1 * i, 1.1 * j, 1.1 * k));
        builder.Add(block, one.Moved(TopLoc_Location(place)));
        ++faces;
      }
    }
  }
  gp_Trsf tilt;
  tilt.SetRotation(gp_Ax1(gp_Pnt(1.0, 2.0, 3.0), gp_Dir(1.0, 0.7, 0.2)), 0.75);
  for (const bool tilted : {false, true}) {
    const std::string name = tilted ? "a tilted block of faces" : "a block of faces";
    const TopoDS_Shape shape = tilted ? block.Moved(TopLoc_Location(tilt)) : TopoDS_Shape(block);
    Bnd_Box all;
    for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
      const Sides s = sides_of(mitcad::geometry::trimmed_face_box(TopoDS::Face(it.Current())));
      all.Update(s[0], s[1], s[2], s[3], s[4], s[5]);
    }
    int measured = 0;
    const Sides got = sides_of(mitcad::geometry::trimmed_box(shape, &measured));
    std::printf("%s: %d of %d faces measured\n", name.c_str(), measured, faces);
    check_near(got, sides_of(all), 1e-12, name);
    check(measured > 0 && measured <= faces, name + ": the faces measured are counted");
    if (tilted) {
      check(measured <= faces / 2, name + ": the faces inside it are not measured");
    }
  }
}

} // namespace

MITCAD_BUNDLED_TEST(trimmed_box) {
  timed("the block of faces", test_many_faces);
  timed("the synthetic faces", test_synthetic);
  timed("the ruled face", test_ruled);
  timed("the faces of many edges", test_many_edges);
  timed("bend-24.brep", [] { test_case("bend-24.brep", gp_Pnt(-25.901310, 0.452109, 1.1)); });
  timed("bend-30.brep", [] { test_case("bend-30.brep", gp_Pnt(-28.090465, 0.490321, 1.1)); });
  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("ok\n");
  return 0;
}
