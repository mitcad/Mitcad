// SPDX-License-Identifier: MIT
// The hatch over Section Analysis' caps (mitcad#2146,
// view/SectionHatch.hpp): every vertex of its lines lies in the section
// plane within 0.000001 mm and inside a cap, for caps of 10 mm and of
// 1000 mm, in a plane along the axes and in a slanted one far from the
// origin, at 45 and at 135 degrees; an L-shaped cap's lines stop at its
// inside corner; the measure of the distance from the plane reads a hatch
// moved off it; a face left without a triangulation among meshed caps is
// neither hatched nor meshed (mitcad#4530); caps of a small and a large
// body hatched at the section's one spacing (mitcad#5023).
#include "UnitTests.hpp"
#include "view/SectionHatch.hpp"

#include <cmath>
#include <cstdio>
#include <set>
#include <utility>
#include <vector>

#include <Bnd_Box.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Poly_Triangulation.hxx>
#include <TopLoc_Location.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "section_hatch.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// What the ticket asks: in the plane within a millionth of a millimetre.
constexpr double kInPlane = 1.0e-6;

// The point at (u, v) of the plane's own coordinates.
gp_Pnt at(const gp_Ax3& plane, double u, double v) {
  return plane.Location().Translated(gp_Vec(plane.XDirection()) * u + gp_Vec(plane.YDirection()) * v);
}

// A cap: the polygon of (u, v) corners in the plane, as a face.
TopoDS_Face capOf(const gp_Ax3& plane, const std::vector<std::pair<double, double>>& corners) {
  BRepBuilderAPI_MakePolygon polygon;
  for (const auto& [u, v] : corners) {
    polygon.Add(at(plane, u, v));
  }
  polygon.Close();
  return BRepBuilderAPI_MakeFace(gp_Pln(plane), polygon.Wire(), true).Face();
}

// The caps of a cut of `size` mm: a square and, beside it, an L whose
// inside corner a line has to stop at.
TopoDS_Shape capsOf(const gp_Ax3& plane, double size) {
  const double s = size;
  TopoDS_Compound caps;
  BRep_Builder builder;
  builder.MakeCompound(caps);
  builder.Add(caps, capOf(plane, {{0, 0}, {s, 0}, {s, s}, {0, s}}));
  builder.Add(caps, capOf(plane, {{2 * s, 0}, {3 * s, 0}, {3 * s, 0.4 * s}, {2.4 * s, 0.4 * s}, {2.4 * s, s},
                                  {2 * s, s}}));
  return caps;
}

// Whether `point` lies on one of the caps' faces (inside or on the outline).
bool onACap(const TopoDS_Shape& caps, const gp_Pnt& point, double tolerance) {
  for (TopExp_Explorer faces(caps, TopAbs_FACE); faces.More(); faces.Next()) {
    BRepClass_FaceClassifier classifier(TopoDS::Face(faces.Current()), point, tolerance);
    if (classifier.State() != TopAbs_OUT) {
      return true;
    }
  }
  return false;
}

void hatchTests(const char* name, const gp_Ax3& plane, double size, bool mirrored) {
  const TopoDS_Shape caps = capsOf(plane, size);
  const TopoDS_Shape hatch = mitcad::sectionHatch(caps, plane, mirrored, 0.0);
  CHECK(!hatch.IsNull());
  if (hatch.IsNull()) {
    std::fprintf(stderr, "  (%s, %g mm)\n", name, size);
    return;
  }
  const gp_Pln pln(plane);
  const gp_Vec x(plane.XDirection());
  const gp_Vec y(plane.YDirection());
  const gp_Vec along = mirrored ? (x - y) / std::sqrt(2.0) : (x + y) / std::sqrt(2.0);
  int lines = 0;
  int offPlane = 0;
  int outside = 0;
  int crooked = 0;
  for (TopExp_Explorer edges(hatch, TopAbs_EDGE); edges.More(); edges.Next()) {
    ++lines;
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(TopoDS::Edge(edges.Current()), first, last);
    const gp_Pnt a = BRep_Tool::Pnt(first);
    const gp_Pnt b = BRep_Tool::Pnt(last);
    for (const gp_Pnt& p : {a, b}) {
      if (pln.Distance(p) > kInPlane) {
        ++offPlane;
      }
    }
    // The caps' outline is straight: their mesh's boundary is the outline
    // itself, so the lines end on it (rounding aside), and none runs
    // across the L's notch between its arms.
    for (int k = 0; k <= 8; ++k) {
      const gp_Pnt p = a.Translated(gp_Vec(a, b) * (k / 8.0));
      if (!onACap(caps, p, size * 1e-9 + kInPlane)) {
        ++outside;
      }
    }
    const gp_Vec direction(a, b);
    if (direction.Magnitude() <= 0.0 || std::abs(std::abs(direction.Normalized().Dot(along)) - 1.0) > 1e-9) {
      ++crooked;
    }
  }
  CHECK(lines >= 8);
  CHECK(offPlane == 0);
  CHECK(outside == 0);
  CHECK(crooked == 0);
  CHECK(mitcad::sectionHatchPlaneDistance(hatch, plane) <= kInPlane);
  if (offPlane != 0 || outside != 0 || crooked != 0) {
    std::fprintf(stderr, "  (%s, %g mm, %s: %d lines, %d vertices off the plane, %d outside the caps, %d crooked)\n",
                 name, size, mirrored ? "135 deg" : "45 deg", lines, offPlane, outside, crooked);
  }
  // The measure reads a hatch moved off the plane: 1.75 mm along its
  // normal, as the old lift put a 350 mm cut's lines.
  gp_Trsf lift;
  lift.SetTranslation(gp_Vec(plane.Direction()) * 1.75);
  const TopoDS_Shape lifted = BRepBuilderAPI_Transform(hatch, lift, true).Shape();
  CHECK(std::abs(mitcad::sectionHatchPlaneDistance(lifted, plane) - 1.75) < 1e-9);
}

// Caps of a meshed clip with one face left without a triangulation, as
// one the view's mesher failed on or gave up on (mitcad#4530): that face
// gets no lines and is not meshed by the hatch (which could take without
// end on the UI thread); the meshed face is hatched as before.
void unmeshedFaceTests() {
  const gp_Ax3 plane(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0));
  const TopoDS_Face square = capOf(plane, {{0, 0}, {10, 0}, {10, 10}, {0, 10}});
  const TopoDS_Face apart = capOf(plane, {{20, 0}, {30, 0}, {30, 10}, {20, 10}});
  BRepMesh_IncrementalMesh(square, 0.01);
  TopoDS_Compound caps;
  BRep_Builder builder;
  builder.MakeCompound(caps);
  builder.Add(caps, square);
  builder.Add(caps, apart);
  TopLoc_Location location;
  CHECK(!BRep_Tool::Triangulation(square, location).IsNull());
  CHECK(BRep_Tool::Triangulation(apart, location).IsNull());
  const TopoDS_Shape hatch = mitcad::sectionHatch(caps, plane, false, 0.0);
  CHECK(!hatch.IsNull());
  int lines = 0;
  int onApart = 0;
  for (TopExp_Explorer edges(hatch, TopAbs_EDGE); edges.More(); edges.Next()) {
    ++lines;
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(TopoDS::Edge(edges.Current()), first, last);
    for (const TopoDS_Vertex& end : {first, last}) {
      if (BRep_Tool::Pnt(end).X() > 15.0) {
        ++onApart;
      }
    }
  }
  CHECK(lines >= 4);
  CHECK(onApart == 0);
  CHECK(BRep_Tool::Triangulation(apart, location).IsNull());
  // Caps without any triangulation are meshed and hatched, as before.
  TopoDS_Compound bare;
  builder.MakeCompound(bare);
  builder.Add(bare, capOf(plane, {{20, 0}, {30, 0}, {30, 10}, {20, 10}}));
  CHECK(!mitcad::sectionHatch(bare, plane, false, 0.0).IsNull());
}

// The lines of `hatch` on the faces left of x = 20 of the plane's own
// coordinates (`onLeft`) or right of it (`onRight`), by their number k
// across: each line lies (k + 0.5) spacings across from the plane's
// origin. A line off that grid is counted in `offGrid`.
void linesByFace(const TopoDS_Shape& hatch, const gp_Ax3& plane, bool mirrored, double spacing,
                 std::set<long>& onLeft, std::set<long>& onRight, int& offGrid) {
  const gp_Vec x(plane.XDirection());
  const gp_Vec y(plane.YDirection());
  const gp_Vec across = mirrored ? (x + y) / std::sqrt(2.0) : (x - y) / std::sqrt(2.0);
  for (TopExp_Explorer edges(hatch, TopAbs_EDGE); edges.More(); edges.Next()) {
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(TopoDS::Edge(edges.Current()), first, last);
    const gp_Vec p(plane.Location(), BRep_Tool::Pnt(first));
    const double k = p.Dot(across) / spacing - 0.5;
    if (std::abs(k - std::round(k)) > 1e-6) {
      ++offGrid;
    }
    (p.Dot(x) < 20.0 ? onLeft : onRight).insert(std::lround(k));
  }
}

// One spacing for every cap of a section (mitcad#5023): the caps of a
// 10 mm and of a 200 mm block cut by one plane, hatched together or each
// apart (two bodies' caps, as the section worker hatches them), at the
// spacing of the blocks' box (a 150th of its diagonal): every line of both
// lies on the one grid of (k + 0.5) spacings across from the plane's
// origin, each face's lines one spacing apart without a gap and as many
// as its width across holds at that spacing (the 10 mm face no longer
// gets about eight lines of its own), each face's lines the same hatched
// together or alone, and the plane moved along the blocks gives the same
// spacing and lines.
void oneSpacingTests() {
  Bnd_Box shown;
  CHECK(mitcad::sectionHatchSpacing(shown) == 0.0);
  shown.Add(gp_Pnt(0, 0, 0));
  shown.Add(gp_Pnt(10, 10, 10));
  shown.Add(gp_Pnt(50, 0, 0));
  shown.Add(gp_Pnt(250, 200, 200));
  const double spacing = mitcad::sectionHatchSpacing(shown);
  CHECK(std::abs(spacing - std::sqrt(250.0 * 250.0 + 2.0 * 200.0 * 200.0) / 150.0) < 1e-9);
  std::set<long> firstSmall;
  for (const double z : {3.0, 7.0}) {
    const gp_Ax3 plane(gp_Pnt(0, 0, z), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0));
    const TopoDS_Face smallCap = capOf(plane, {{0, 0}, {10, 0}, {10, 10}, {0, 10}});
    const TopoDS_Face largeCap = capOf(plane, {{50, 0}, {250, 0}, {250, 200}, {50, 200}});
    TopoDS_Compound both;
    BRep_Builder builder;
    builder.MakeCompound(both);
    builder.Add(both, smallCap);
    builder.Add(both, largeCap);
    for (const bool mirrored : {false, true}) {
      std::set<long> smallTogether;
      std::set<long> largeTogether;
      std::set<long> smallAlone;
      std::set<long> largeAlone;
      std::set<long> none;
      int offGrid = 0;
      linesByFace(mitcad::sectionHatch(both, plane, mirrored, spacing), plane, mirrored, spacing, smallTogether,
                  largeTogether, offGrid);
      linesByFace(mitcad::sectionHatch(smallCap, plane, mirrored, spacing), plane, mirrored, spacing, smallAlone,
                  none, offGrid);
      linesByFace(mitcad::sectionHatch(largeCap, plane, mirrored, spacing), plane, mirrored, spacing, none,
                  largeAlone, offGrid);
      CHECK(offGrid == 0);
      CHECK(none.empty());
      CHECK(smallTogether == smallAlone);
      CHECK(largeTogether == largeAlone);
      // Lines one spacing apart across each face, as many as its width
      // across (10 and 200 times the square root of 2) holds.
      for (const auto& [lines, width] : {std::make_pair(smallAlone, 10.0 * std::sqrt(2.0)),
                                         std::make_pair(largeAlone, 200.0 * std::sqrt(2.0))}) {
        CHECK(!lines.empty());
        if (lines.empty()) {
          continue;
        }
        const long count = static_cast<long>(lines.size());
        CHECK(*lines.rbegin() - *lines.begin() + 1 == count);
        CHECK(std::abs(static_cast<double>(count) - width / spacing) <= 1.0);
      }
      if (!mirrored) {
        if (firstSmall.empty()) {
          firstSmall = smallAlone;
        } else {
          CHECK(smallAlone == firstSmall);
        }
      }
      if (offGrid != 0 || smallTogether != smallAlone || largeTogether != largeAlone) {
        std::fprintf(stderr, "  (one spacing at z %g, %s: %d lines off the grid)\n", z,
                     mirrored ? "135 deg" : "45 deg", offGrid);
      }
    }
  }
}

void planeTests(const char* name, const gp_Ax3& plane) {
  for (const double size : {10.0, 1000.0}) {
    hatchTests(name, plane, size, false);
    hatchTests(name, plane, size, true);
  }
}

} // namespace

int sectionHatchTests() {
  // Along the axes: the XY plane, and YZ moved 10 mm along X.
  planeTests("xy", gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)));
  planeTests("yz at 10", gp_Ax3(gp_Pnt(10, 0, 0), gp_Dir(1, 0, 0), gp_Dir(0, 1, 0)));
  // Slanted and far from the origin, where rounding shows first.
  const gp_Dir normal(1, 2, 3);
  const gp_Dir xDirection = gp_Dir(gp_Vec(normal).Crossed(gp_Vec(0, 0, 1)));
  planeTests("slanted", gp_Ax3(gp_Pnt(1234.5, -678.9, 4321.0), normal, xDirection));
  // No caps, no hatch; a null hatch is 0 off the plane.
  const gp_Ax3 xy;
  CHECK(mitcad::sectionHatch(TopoDS_Shape(), xy, false, 1.0).IsNull());
  CHECK(mitcad::sectionHatchPlaneDistance(TopoDS_Shape(), xy) == 0.0);
  unmeshedFaceTests();
  oneSpacingTests();
  return failures;
}
MITCAD_UNIT_TEST(sectionHatchTests);
