// SPDX-License-Identifier: MIT
// Port patch 4307 (mitcad#4307, MitCad Cloud report #1496): the sharp thick
// solid of a body with a dome poking out through a slanted side, the dome
// standing on the removed bottom.
//
// The body: a block x -40..17.45, y -40..40, z 0..40, its side at
// x = 17.45 turned 15 degrees in about its bottom edge (x = 17.45 - z tan 15),
// and a dome joined, a quarter disc in x = 0 revolved half a turn about -z
// through x > 0 (as a revolve builds it), poking out of the slanted side
// only. The bottom (z = 0) is removed, the offset 4 mm, the intersection join
// (Sharp).
//
// 1. The lens: a dome of 30 about the origin, standing on the bottom. The
//    dome's face outside the block is bounded by two arcs, its foot on the
//    bottom and its section with the slanted side; the section of the dome's
//    offset with the side's offset is a whole circle, and the arc over the
//    dome's edge, above the bottom's plane, runs across the circle's origin.
//    No vertex lay there, so TrimEdge took the range from the smallest to
//    the largest parameter, the arc below the bottom's plane, and the dome's
//    offset got no loop (not done, inside and outside). The patch makes a
//    vertex at the origin and cuts the edge in two there. The dome's foot
//    also splits the slanted side's edge on the bottom in two; the section
//    of the bottom with the side's offset is one line past both, and the
//    second edge got no section of its own (only patch 4194's caps with
//    steps did): its offset edge, 1.035 mm below the bottom, stood for it,
//    and the dome's section met it there. Each such edge now gets its own
//    section on any cap. Both changes are needed here.
// 2. The cap: a dome of 20 about (0, 0, 8), standing on its own flat foot
//    at z = 8, poking out of the side above the bottom: the first change
//    alone (the dome's arc across the circle's origin) made it build.
//
// Expected: one valid solid whose volume is the body's less the cavity
// (inside) or the grown body's less the body (outside), the cavity and the
// grown body built independently of the offset as the union of the block
// and the dome each moved by 4 mm (their faces moved along their normals,
// the bottom kept at z = 0): within 1e-5 (the OCCT lab: 53 103 and
// 53 102.4 inside, 66 221 and 66 221.3 outside for the lens; 52 022 and
// 52 021.6, 65 043 and 65 043 for the cap, DRAW printing six digits).
// Without the patch: not done.
//
// 3. The offset of a face on a spindle torus (its minor radius 30 over its
//    major one 10), the face all on one side of the torus's axis: outside it
//    (v from -0.5 to 0.5), where the torus's normals are the tube's own
//    direction, or beyond it (v from 2.6 to 3.6), where they are the
//    opposite. The kernel's offset of the face was a general offset surface,
//    which beyond the axis lies on the other side of the tube (twice the
//    offset off); the whole design of the report (a sweep over a tight arc,
//    its sides on such a torus, mirrored) failed to fuse its vertices: a
//    section extended over a side's offset past the axis got a tolerance of
//    twice the offset (9.4 mm at a 4 mm wall), and vertices 20 mm apart were
//    fused into one. Now the face's offset is the torus of the same axes and
//    the minor radius offset the way of its normals (r + d outside the axis,
//    r - d beyond it), the same parameters. Expected: every point of the
//    offset face's surface, at v all round the tube, at that radius from the
//    tube's centre circle within 1e-9, inside and outside (d = -4 and 4).
//    Without the patch: off by 8 (2 d) where the surface's normal turns over.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffset_Offset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_Surface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kSide = 17.449568045995118; // the slanted side's foot, x
constexpr double kWall = 4.0;

TopoDS_Shape unified(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return shape;
  }
  ShapeUpgrade_UnifySameDomain unify(shape);
  unify.Build();
  return unify.Shape();
}

TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse fuse(a, b);
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return TopoDS_Shape();
  }
  return unified(fuse.Shape());
}

// The block from x0 to past the slanted side, y from -half to half, z from 0
// to top, its slanted side moved by `moved` along its outward normal.
TopoDS_Shape slanted_block(double x0, double half, double top, double moved) {
  const double angle = 15.0 * test::kPi / 180.0;
  const TopoDS_Shape block =
      BRepPrimAPI_MakeBox(gp_Pnt(x0, -half, 0.0), kSide + 60.0 - x0, 2.0 * half, top).Shape();
  // The half-space past the side: a large box turned about its bottom edge
  // and moved along the side's normal (cos 15, 0, sin 15).
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(kSide, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0)), -angle);
  gp_Trsf move;
  move.SetTranslation(gp_Vec(moved * std::cos(angle), 0.0, moved * std::sin(angle)));
  const TopoDS_Shape past = BRepBuilderAPI_Transform(
      BRepPrimAPI_MakeBox(gp_Pnt(kSide, -200.0, -200.0), 200.0, 400.0, 400.0).Shape(), move * turn, true)
                                .Shape();
  BRepAlgoAPI_Cut cut(block, past);
  if (!cut.IsDone() || cut.HasErrors()) {
    return TopoDS_Shape();
  }
  return unified(cut.Shape());
}

// The region of x = 0 with y >= 0 and z >= foot within r of (0, 0, centre),
// revolved half a turn about -z through x > 0.
TopoDS_Shape dome(double r, double centre, double foot) {
  const double y1 = std::sqrt(r * r - (foot - centre) * (foot - centre));
  const double from = std::asin((foot - centre) / r);
  const double middle = 0.5 * (from + 0.5 * test::kPi);
  const gp_Pnt p0(0.0, 0.0, foot);
  const gp_Pnt p1(0.0, y1, foot);
  const gp_Pnt pm(0.0, r * std::cos(middle), centre + r * std::sin(middle));
  const gp_Pnt p2(0.0, 0.0, centre + r);
  const GC_MakeArcOfCircle arc(p1, pm, p2);
  if (!arc.IsDone()) {
    return TopoDS_Shape();
  }
  BRepBuilderAPI_MakeWire wire(BRepBuilderAPI_MakeEdge(p0, p1).Edge(), BRepBuilderAPI_MakeEdge(arc.Value()).Edge(),
                               BRepBuilderAPI_MakeEdge(p2, p0).Edge());
  if (!wire.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Face disc = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  BRepPrimAPI_MakeRevol revol(disc, gp_Ax1(gp_Pnt(0.0, 0.0, centre), gp_Dir(0.0, 0.0, -1.0)), test::kPi);
  if (!revol.IsDone()) {
    return TopoDS_Shape();
  }
  return revol.Shape();
}

struct Dome {
  const char* what;
  double r;
  double centre;
  double foot;
};

// The body with `dome` moved by `moved` (the block's faces and the dome's
// sphere along their normals; the dome's flat foot, where it has one, too;
// the bottom stays at z = 0).
TopoDS_Shape body_moved(const Dome& d, double moved) {
  const double foot = d.foot > 0.0 ? d.foot - moved : 0.0;
  return fused(slanted_block(-40.0 - moved, 40.0 + moved, 40.0 + moved, moved), dome(d.r + moved, d.centre, foot));
}

// The faces of the body at z = 0.
NCollection_List<TopoDS_Shape> bottom_of(const TopoDS_Shape& body) {
  NCollection_List<TopoDS_Shape> faces;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(it.Current(), box, false, false);
    double x1 = 0.0, y1 = 0.0, z1 = 0.0, x2 = 0.0, y2 = 0.0, z2 = 0.0;
    box.Get(x1, y1, z1, x2, y2, z2);
    if (std::abs(z1) < 1e-6 && std::abs(z2) < 1e-6) {
      faces.Append(it.Current());
    }
  }
  return faces;
}

void check_wall(const Dome& d, double offset) {
  char what[96];
  std::snprintf(what, sizeof what, "%s, %s %g", d.what, offset < 0.0 ? "inside" : "outside", std::abs(offset));
  const TopoDS_Shape body = body_moved(d, 0.0);
  const TopoDS_Shape moved = body_moved(d, offset);
  CHECK(port::valid(body));
  CHECK(port::valid(moved));
  if (!port::valid(body) || !port::valid(moved)) {
    return;
  }
  const NCollection_List<TopoDS_Shape> removed = bottom_of(body);
  CHECK(removed.Extent() == 1);
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, removed, offset, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the thick solid raised '%s'\n", what, failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::printf("%s: not done\n", what);
    return;
  }
  const TopoDS_Shape result = maker.Shape();
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  const double v = std::abs(port::volume_of(result));
  const double expected = std::abs(port::volume_of(moved) - port::volume_of(body));
  std::printf("%s: %.6f mm3 (expected %.6f)\n", what, v, expected);
  CHECK(std::abs(v - expected) <= 1e-5 * expected);
}

const Dome kLens{"a dome of 30 on the bottom", 30.0, 0.0, 0.0};
const Dome kCap{"a dome of 20 on its own foot", 20.0, 8.0, 8.0};

void test_lens_inside() { check_wall(kLens, -kWall); }

void test_lens_outside() { check_wall(kLens, kWall); }

void test_cap_inside() { check_wall(kCap, -kWall); }

void test_cap_outside() { check_wall(kCap, kWall); }

// The offset by `offset` of the face of the spindle torus (major 10, minor
// 30, about z) between v1 and v2 (u from 0 to 1): its surface all round the
// tube at the minor radius `expected` from the tube's centre circle.
void check_spindle_offset(const char* side, double v1, double v2, double offset, double expected) {
  constexpr double kMajor = 10.0;
  constexpr double kMinor = 30.0;
  const occ::handle<Geom_ToroidalSurface> torus = new Geom_ToroidalSurface(gp_Ax3(gp::XOY()), kMajor, kMinor);
  BRepBuilderAPI_MakeFace face(torus, 0.0, 1.0, v1, v2, 1e-7);
  CHECK(face.IsDone());
  if (!face.IsDone()) {
    return;
  }
  BRepOffset_Offset made;
  try {
    OCC_CATCH_SIGNALS
    made.Init(face.Face(), offset, true, GeomAbs_Intersection);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "spindle torus %s, %g: the offset raised '%s'\n", side, offset, failure.what());
    CHECK(false);
    return;
  }
  CHECK(made.Status() == BRepOffset_Good);
  const TopoDS_Face& offset_face = made.Face();
  CHECK(!offset_face.IsNull());
  if (offset_face.IsNull()) {
    return;
  }
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(offset_face, location);
  CHECK(!surface.IsNull());
  if (surface.IsNull()) {
    return;
  }
  double worst = 0.0;
  for (const double u : {0.0, 0.5, 1.0}) {
    const gp_Pnt centre(kMajor * std::cos(u), kMajor * std::sin(u), 0.0);
    for (int k = 0; k < 64; ++k) {
      const double v = 2.0 * test::kPi * k / 64.0;
      const gp_Pnt p = surface->Value(u, v).Transformed(location.Transformation());
      worst = std::max(worst, std::abs(p.Distance(centre) - expected));
    }
  }
  std::printf("spindle torus %s, %g: worst %.3g mm off the minor radius %g\n", side, offset, worst, expected);
  CHECK(worst <= 1e-9);
}

void test_spindle_outside_axis() {
  check_spindle_offset("outside its axis", -0.5, 0.5, -kWall, 30.0 - kWall);
  check_spindle_offset("outside its axis", -0.5, 0.5, kWall, 30.0 + kWall);
}

void test_spindle_beyond_axis() {
  check_spindle_offset("beyond its axis", 2.6, 3.6, -kWall, 30.0 + kWall);
  check_spindle_offset("beyond its axis", 2.6, 3.6, kWall, 30.0 - kWall);
}

} // namespace

MITCAD_PORT_TEST("4307", test_lens_inside);
MITCAD_PORT_TEST("4307", test_lens_outside);
MITCAD_PORT_TEST("4307", test_cap_inside);
MITCAD_PORT_TEST("4307", test_cap_outside);
MITCAD_PORT_TEST("4307", test_spindle_outside_axis);
MITCAD_PORT_TEST("4307", test_spindle_beyond_axis);
