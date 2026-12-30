// SPDX-License-Identifier: MIT
// Port patch 6146 (mitcad#6146, MitCad Cloud feedback #2364): the Sharp
// shell (the thick solid, intersection join) of a tube, a loft from its
// circle to a stadium and the stadium extruded on, with both ends open.
//
// The loft's edge with the tube turns from concave to convex at four points
// (port patch 2418 joins the branch along such an edge across them), and so
// does its edge with the stadium's sides. The kernel's walk along the
// offsets' intersection is near both offsets where they touch, but microns
// beside their intersection; it creeps there, swings past the point, ends
// short of it, or leaves a part of a rim out. The offset faces' edges beside
// a corner of the stadium then ended microns apart and the faces lost their
// wires: the wall came out closed over the open ends and invalid, or the
// thick solid was not done. Which one depends on the proportions, on which
// way round the sections run and on the last digits of the loft's surface.
// The patch finds the section along the crease itself, on both offsets,
// past the crease's end too and split at the faces' seams. A wall that
// fails here is made once more with the crease's trace on.
//
// The bodies: tubes of radius 50, 48 and 46.8 (of 48 the turn is 0.1 mm beside
// the stadium's corner, in the half circle; of 46.8, shelled 1 mm, it is
// 0.026 mm beside it in the straight side, mitcad#7260: the half circle's
// section was taken from the walk where that said it was within 1e-4), a
// stadium of two half circles of radius 15 with centres 90 either side of the
// axis, the loft MitCad's (its side one face, by arc length), built with the
// sections in either order. From the stadium down it is another body: it
// starts at a corner of the stadium and on the ray through that corner on the
// circle, so its side
// is twisted a little, its creases turn at other places and its seam is at
// that corner. Two walls more with the stadium extruded from its profile, as
// MitCad's Extrude makes it: the round face at +X then runs over the parameter
// where its cylinder starts again, in the middle of the face, which is no seam
// of that face (the section split there left one part's curve a
// turn beside the face, which got no loop). Each shelled 2 mm (46.8: 1 mm) inside with both
// ends open: one valid solid of the volume of the wall integrated from the
// sides' offsets (within 1e-5), points under both ends outside it.
//
// Port patch 7807 (mitcad#7807): where the section along a crease is found
// without the walk, the offset faces are not intersected, and two of them are
// not intersected again for each edge they share
// (BRepOffset_Tool::ThreadWorkCounts). That was most of a shell's time.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepOffset_Tool.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_List.hxx>
#include <OSD_Environment.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <gp_Ax2.hxx>

#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "port_test.hpp"

namespace {

namespace g = mitcad::geometry;

constexpr double kPiHere = 3.14159265358979323846;
constexpr double kFoot = 30.0;
constexpr double kRim = 120.0;
constexpr double kTop = 150.0;
constexpr double kStadium = 15.0;

g::Region stadium(double half) {
  const auto line = [](const char* name, double x0, double y0, double x1, double y1) {
    g::Segment s;
    s.name = name;
    s.kind = g::SegmentKind::Line;
    s.start = gp_Pnt2d(x0, y0);
    s.end = gp_Pnt2d(x1, y1);
    return s;
  };
  const auto arc = [](const char* name, double cx, double from) {
    g::Segment s;
    s.name = name;
    s.kind = g::SegmentKind::Arc;
    s.center = gp_Pnt2d(cx, 0);
    s.radius = kStadium;
    s.start_angle = from;
    s.end_angle = from + kPiHere;
    return s;
  };
  g::Region region;
  region.name = "r{c1,c2,c3,c4}";
  region.loops.push_back(
      g::Loop{{line("c1", half, kStadium, -half, kStadium), arc("c4", -half, 0.5 * kPiHere),
               line("c3", -half, -kStadium, half, -kStadium), arc("c2", half, -0.5 * kPiHere)}});
  return region;
}

// The loft; `down` with the stadium as its first section, from its corner.
TopoDS_Shape mitcad_loft(double radius, double half, bool down) {
  g::LoftSection circle;
  circle.frame.origin = gp_Pnt(0, 0, kFoot);
  circle.region = g::circle_region(0, 0, radius);
  g::LoftSection slot;
  slot.frame.origin = gp_Pnt(0, 0, kRim);
  slot.region = stadium(half);
  g::LoftSpec spec;
  spec.feature = "F3";
  spec.sections = down ? std::vector<g::LoftSection>{slot, circle} : std::vector<g::LoftSection>{circle, slot};
  spec.merge_tangent = true;
  return g::loft(spec)->occt();
}

TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse fuse(a, b);
  CHECK(fuse.IsDone() && !fuse.HasErrors());
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape(), true, true, false);
  unify.Build();
  return unify.Shape();
}

// How the stadium's prism is made: joined from a box and two cylinders, or
// extruded from its profile.
enum class Prism { Joined, Extruded };

TopoDS_Shape extruded_stadium(double half) {
  g::ExtrudeSpec spec;
  spec.feature = "F2";
  spec.frame.origin = gp_Pnt(0, 0, kRim);
  spec.regions = {stadium(half)};
  spec.end = kTop - kRim;
  return g::extrude(spec)->occt();
}

TopoDS_Shape transition(double radius, double half, bool down, Prism made) {
  const gp_Dir up(0, 0, 1);
  // (The half circles' seams inside the box, so that they go with the
  // union.)
  const double height = kTop - kRim;
  const TopoDS_Shape right =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(half, 0, kRim), up, gp_Dir(-1, 0, 0)), kStadium, height).Shape();
  const TopoDS_Shape left =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(-half, 0, kRim), up, gp_Dir(1, 0, 0)), kStadium, height).Shape();
  const TopoDS_Shape middle =
      BRepPrimAPI_MakeBox(gp_Pnt(-half, -kStadium, kRim), 2 * half, 2 * kStadium, height).Shape();
  const TopoDS_Shape prism = made == Prism::Extruded ? extruded_stadium(half) : fused(fused(middle, right), left);
  const TopoDS_Shape tube = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), up), radius, kFoot).Shape();
  return fused(fused(mitcad_loft(radius, half, down), prism), tube);
}

void add_face_at(const TopoDS_Shape& shape, double z, NCollection_List<TopoDS_Shape>& faces) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(it.Current(), box, false, false);
    double x1 = 0, y1 = 0, z1 = 0, x2 = 0, y2 = 0, z2 = 0;
    box.Get(x1, y1, z1, x2, y2, z2);
    if (std::abs(z1 - z) < 1e-5 && std::abs(z2 - z) < 1e-5) {
      faces.Append(it.Current());
    }
  }
}

bool outside(const TopoDS_Shape& solid, const gp_Pnt& p) {
  BRepClass3d_SolidClassifier classifier(solid, p, 1e-7);
  return classifier.State() == TopAbs_OUT;
}

void make_wall(BRepOffsetAPI_MakeThickSolid& maker, const TopoDS_Shape& solid,
               const NCollection_List<TopoDS_Shape>& open, double thickness) {
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(solid, open, -thickness, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection,
                               false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "  the thick solid raised '%s'\n", failure.what());
  }
}

void check_wall(double radius, double half, double thickness, bool down, double expected,
                Prism made = Prism::Joined) {
  std::printf("a tube of %g, a stadium of 2 x %g%s, %s, %g mm\n", radius, half,
              made == Prism::Extruded ? " extruded" : "", down ? "lofted down" : "lofted up", thickness);
  const TopoDS_Shape body = transition(radius, half, down, made);
  CHECK(port::valid(body) && port::count_of(body, TopAbs_FACE) == 8);
  TopExp_Explorer solid(body, TopAbs_SOLID);
  CHECK(solid.More());
  if (!solid.More()) {
    return;
  }
  NCollection_List<TopoDS_Shape> open;
  add_face_at(body, 0.0, open);
  add_face_at(body, kTop, open);
  CHECK(open.Extent() == 2);
  BRepOffsetAPI_MakeThickSolid maker;
  BRepOffset_Tool::ThreadWorkCounts() = BRepOffset_Tool::WorkCounts();
  make_wall(maker, solid.Current(), open, thickness);
  const BRepOffset_Tool::WorkCounts work = BRepOffset_Tool::ThreadWorkCounts();
  std::printf("  the offsets of %zu edges' faces, %zu of them walked; %zu pairs to intersect, %zu made\n",
              work.CreasesAsked, work.CreasesWalked, work.PairsAsked, work.PairsMade);
  CHECK(work.CreasesWalked < work.CreasesAsked);
  CHECK(work.PairsMade > 0 && work.PairsMade < work.PairsAsked);
  if (!maker.IsDone() || !port::valid(maker.Shape())) {
    // (Once more with the crease's trace: which wall fails depends on the
    // last digits of the loft's surface, so the log has to show why.)
    OSD_Environment trace("MITCAD_TRACE_OFFSET_CREASE", "1");
    trace.Build();
    BRepOffsetAPI_MakeThickSolid traced;
    make_wall(traced, solid.Current(), open, thickness);
    trace.Remove();
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::fprintf(stderr, "  not done: error %d\n", static_cast<int>(maker.MakeOffset().Error()));
    return;
  }
  const TopoDS_Shape wall = maker.Shape();
  CHECK(port::valid(wall));
  CHECK(port::count_of(wall, TopAbs_SOLID) == 1);
  // The body's six sides, their offsets and the two ends of the wall.
  CHECK(port::count_of(wall, TopAbs_FACE) == 14);
  // (MitCad's measure, span by span between the surfaces' knots: the kernel's
  // integration over the whole loft's offset is far off, -6051 for the
  // reported body.)
  const double volume = g::volume(g::Shape(wall));
  std::printf("  the volume %.4f, expected %.4f\n", volume, expected);
  CHECK(std::abs(volume - expected) < 1e-5 * expected);
  for (const double x : {0.0, 0.4, 0.8}) {
    CHECK(outside(wall, gp_Pnt(x * radius, 0, 0.25 * thickness)));
    CHECK(outside(wall, gp_Pnt(x * half, 0, kTop - 0.25 * thickness)));
  }
}

// (The volumes: the closed form of the offsets, integrated, for each of the
// two bodies.)
void test_reported_body() {
  check_wall(50.0, 90.0, 2.0, false, 113788.105441);
  check_wall(50.0, 90.0, 2.0, true, 113684.823688);
}

void test_turn_beside_a_corner() {
  check_wall(46.8, 90.0, 1.0, false, 55848.948746);
  check_wall(48.0, 90.0, 2.0, false, 111825.041689);
}

void test_extruded_stadium() {
  check_wall(50.0, 90.0, 2.0, false, 113788.105441, Prism::Extruded);
  check_wall(50.0, 90.0, 2.0, true, 113684.823688, Prism::Extruded);
}

} // namespace

MITCAD_PORT_TEST("6146", test_reported_body);
MITCAD_PORT_TEST("6146", test_turn_beside_a_corner);
MITCAD_PORT_TEST("6146", test_extruded_stadium);
