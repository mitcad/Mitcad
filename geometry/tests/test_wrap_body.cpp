// SPDX-License-Identifier: MIT
// Wrap Body (mitcad#5024): bodies bent round an axis parallel to a neutral
// plane.
// - A plate 20 across the axis, 10 along it and 2 thick, its bottom the
//   neutral plane 50 above the axis (R = 50): a cylinder
//   segment of 0.4 rad from radius 50 to 52, 408 mm3, one valid solid; its
//   bottom an exact cylinder of radius 50 whose area stays 200 mm2, its top
//   one of radius 52 (208 mm2), its ends across the axis planes, its ends
//   along the axis planes through the axis at -0.2 and 0.2 rad, its edges
//   along the axis lines; the faces keep their names; the plate is not
//   changed; the extent in the wrap's coordinates.
// - The same plate with a round hole through it: one valid solid of the
//   volume the map's stretch (R + h) / R gives, the hole's wall a B-spline.
// - Refusals in words: a body that reaches the axis, a body wider than one
//   full turn, an axis not parallel to the neutral plane, an axis on it, a
//   full turn asked for a body that does not go once round.
// - (mitcad#5420) Full turns: a strip 200 across at R = 200 / 2 pi is one
//   valid closed ring, its ends joined; a row of ten hexagonal tiles joined
//   into one body likewise; two strips side by side at the radius of their
//   combined width meet without a gap; 180 degrees makes half a ring.
// - (mitcad#5803) A ring of six wrapped tiles with holes, joined, wrapped
//   again round another axis: one valid solid, its faces under their names.

#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedMap.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/wrap_body.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

// The plate: x from -10 to 10 (across the axis), y from 0 to 10 (along
// it), z from 0 to 2. Its faces P:bottom (z = 0), P:top (z = 2), P:x0 and
// P:x1 (x = -10 and 10), P:y0 and P:y1 (y = 0 and 10); with a hole of
// `hole` diameter through it at (0, 5), P:hole. A strip of another `width`
// from `x0` across, without a hole, for the full turns (mitcad#5420).
g::ShapePtr plate(double hole = 0.0, double x0 = -10.0, double width = 20.0) {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(x0, 0, 0), width, 10.0, 2.0).Shape();
  if (hole > 0.0) {
    body = BRepAlgoAPI_Cut(body,
                           BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 5, -1), gp_Dir(0, 0, 1)), hole / 2.0, 4.0).Shape())
               .Shape();
  }
  std::vector<g::Shape::NamedFace> names;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    std::string name = "P:hole";
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Pnt at = surface.Plane().Location();
      const gp_Dir n = surface.Plane().Axis().Direction();
      if (n.IsParallel(gp::DZ(), 1e-9)) {
        name = at.Z() < 1.0 ? "P:bottom" : "P:top";
      } else if (n.IsParallel(gp::DX(), 1e-9)) {
        name = at.X() < x0 + 0.5 * width ? "P:x0" : "P:x1";
      } else {
        name = at.Y() < 5.0 ? "P:y0" : "P:y1";
      }
    }
    names.push_back({f.Current(), {name}});
  }
  return std::make_shared<g::Shape>(body, names);
}

// The neutral plane z = 0, the axis along y at z = -50: the plate's points
// all away from the axis (h = z).
g::WrapBodySpec below(double radius) {
  g::WrapBodySpec spec;
  spec.origin = {0, 0, 0};
  spec.along = {0, 1, 0};
  spec.away = {0, 0, 1};
  spec.radius = radius;
  return spec;
}

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

double area(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

int solids(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// The one face named `name`.
TopoDS_Face named(const g::Shape& shape, const std::string& name) {
  const std::vector<int> found = shape.find_faces(name);
  CHECK(found.size() == 1);
  return found.empty() ? TopoDS_Face() : shape.face(found.front());
}

void test_plate() {
  const g::ShapePtr flat = plate();
  const g::ShapePtr wrapped = g::wrap_body(*flat, below(50.0));
  CHECK(wrapped != nullptr);
  if (!wrapped) {
    return;
  }
  CHECK(BRepCheck_Analyzer(wrapped->occt()).IsValid());
  CHECK(solids(wrapped->occt()) == 1);
  CHECK(wrapped->face_count() == 6);
  // 0.4 / 2 (52^2 - 50^2) 10.
  CHECK_NEAR(volume(wrapped->occt()), 408.0);
  // The neutral face keeps its lengths: an exact cylinder of radius 50
  // about the axis, 200 mm2; the top one of radius 52.
  const BRepAdaptor_Surface bottom(named(*wrapped, "P:bottom"));
  CHECK(bottom.GetType() == GeomAbs_Cylinder);
  if (bottom.GetType() == GeomAbs_Cylinder) {
    CHECK_NEAR(bottom.Cylinder().Radius(), 50.0);
    CHECK(bottom.Cylinder().Axis().Direction().IsParallel(gp::DY(), 1e-12));
    CHECK(bottom.Cylinder().Axis().Location().Distance(gp_Pnt(0, bottom.Cylinder().Axis().Location().Y(), -50)) <
          1e-9);
  }
  CHECK_NEAR(area(named(*wrapped, "P:bottom")), 200.0);
  const BRepAdaptor_Surface top(named(*wrapped, "P:top"));
  CHECK(top.GetType() == GeomAbs_Cylinder);
  if (top.GetType() == GeomAbs_Cylinder) {
    CHECK_NEAR(top.Cylinder().Radius(), 52.0);
  }
  CHECK_NEAR(area(named(*wrapped, "P:top")), 208.0);
  // The ends across the axis stay planes; the ends along it are planes
  // through the axis, turned by -0.2 and 0.2 rad.
  for (const char* end : {"P:y0", "P:y1", "P:x0", "P:x1"}) {
    CHECK(BRepAdaptor_Surface(named(*wrapped, end)).GetType() == GeomAbs_Plane);
  }
  const gp_Dir x1 = BRepAdaptor_Surface(named(*wrapped, "P:x1")).Plane().Axis().Direction();
  CHECK(x1.IsParallel(gp_Dir(std::cos(0.2), 0, -std::sin(0.2)), 1e-9));
  // The corner (10, 0, 0) at 0.2 rad on radius 50.
  bool corner = false;
  for (TopExp_Explorer v(wrapped->occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
    corner = corner || p.Distance(gp_Pnt(50.0 * std::sin(0.2), 0.0, -50.0 + 50.0 * std::cos(0.2))) < 1e-7;
  }
  CHECK(corner);
  // The edges along the axis stay lines. Each edge counted once: an
  // explorer visits an edge once for every face it bounds.
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(wrapped->occt(), TopAbs_EDGE, edges);
  int lines = 0;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(edges(i)));
    if (curve.GetType() == GeomAbs_Line && curve.Line().Direction().IsParallel(gp::DY(), 1e-9)) {
      ++lines;
    }
  }
  if (lines != 4) {
    std::printf("wrap_body: %d of %d edges are lines along the axis\n", lines, edges.Extent());
  }
  CHECK(lines == 4);
  // The plate as it was.
  CHECK_NEAR(volume(flat->occt()), 400.0);
  CHECK(BRepAdaptor_Surface(named(*flat, "P:bottom")).GetType() == GeomAbs_Plane);
  // Its extent in the wrap's coordinates.
  const g::WrapExtent extent = g::wrap_extent(*flat, below(50.0));
  CHECK_NEAR(extent.s[0], -10.0);
  CHECK_NEAR(extent.s[1], 10.0);
  CHECK_NEAR(extent.t[1] - extent.t[0], 10.0);
  CHECK_NEAR(extent.h[0], 0.0);
  CHECK_NEAR(extent.h[1], 2.0);
}

void test_hole() {
  const g::ShapePtr flat = plate(6.0);
  const g::ShapePtr wrapped = g::wrap_body(*flat, below(50.0));
  CHECK(wrapped != nullptr);
  if (!wrapped) {
    return;
  }
  CHECK(BRepCheck_Analyzer(wrapped->occt()).IsValid());
  CHECK(solids(wrapped->occt()) == 1);
  CHECK(wrapped->face_count() == flat->face_count());
  // Each column along h stretched by (R + h) / R: the plate's area times
  // the integral of (50 + h) / 50 over h from 0 to 2, 2.04.
  const double plan = 200.0 - kPi * 9.0;
  CHECK_NEAR_TOL(volume(wrapped->occt()), plan * 2.04, 1e-5);
  CHECK(BRepAdaptor_Surface(named(*wrapped, "P:hole")).GetType() == GeomAbs_BSplineSurface);
  CHECK(BRepAdaptor_Surface(named(*wrapped, "P:bottom")).GetType() == GeomAbs_Cylinder);
  CHECK_NEAR_TOL(area(named(*wrapped, "P:bottom")), plan, 1e-6);
}

// The faces named `name`: how many, all cylinders of `radius`, their area.
double named_cylinders(const g::Shape& shape, const std::string& name, double radius, int& count) {
  const std::vector<int> found = shape.find_faces(name);
  count = static_cast<int>(found.size());
  double total = 0.0;
  for (const int i : found) {
    const BRepAdaptor_Surface surface(shape.face(i));
    CHECK(surface.GetType() == GeomAbs_Cylinder);
    if (surface.GetType() == GeomAbs_Cylinder) {
      CHECK_NEAR(surface.Cylinder().Radius(), radius);
    }
    total += area(shape.face(i));
  }
  return total;
}

// Whether the shape has a vertex within 1e-7 of `p`.
bool has_vertex(const TopoDS_Shape& shape, const gp_Pnt& p) {
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(p) < 1e-7) {
      return true;
    }
  }
  return false;
}

// (mitcad#5420) A strip 200 across, 10 along and 2 thick wrapped once
// round at R = 200 / 2 pi (Bend By Angle at 360 degrees): one valid closed
// ring, its two ends joined, no end face left and none coincident, the
// bottom one cylinder of radius R, 2000 mm2 as flat, the volume of the
// ring 10 pi ((R + 2)^2 - R^2); the strip as it was.
void test_full_turn() {
  const double radius = 200.0 / (2.0 * kPi);
  const g::ShapePtr flat = plate(0.0, -100.0, 200.0);
  g::WrapBodySpec spec = below(radius);
  spec.full_turn = true;
  const g::ShapePtr ring = g::wrap_body(*flat, spec);
  CHECK(ring != nullptr);
  if (!ring) {
    return;
  }
  CHECK(BRepCheck_Analyzer(ring->occt()).IsValid());
  CHECK(solids(ring->occt()) == 1);
  CHECK_NEAR(volume(ring->occt()), 10.0 * kPi * (4.0 * radius + 4.0));
  // The ends met and were joined; the cut across inside the ring is gone.
  CHECK(ring->find_faces("P:x0").empty());
  CHECK(ring->find_faces("P:x1").empty());
  CHECK(ring->find_faces("wrap:split").empty());
  int bottoms = 0;
  CHECK_NEAR(named_cylinders(*ring, "P:bottom", radius, bottoms), 2000.0);
  int tops = 0;
  CHECK_NEAR(named_cylinders(*ring, "P:top", radius + 2.0, tops), 2000.0 * (radius + 2.0) / radius);
  // The halves' faces made one again: bottom, top and the two annuli.
  if (ring->face_count() != 4 || bottoms != 1 || tops != 1) {
    std::printf("wrap_body full turn: %d faces, %d bottom, %d top\n", ring->face_count(), bottoms, tops);
  }
  CHECK(ring->face_count() == 4);
  CHECK(bottoms == 1);
  CHECK(tops == 1);
  for (const char* end : {"P:y0", "P:y1"}) {
    CHECK(BRepAdaptor_Surface(named(*ring, end)).GetType() == GeomAbs_Plane);
  }
  CHECK_NEAR(volume(flat->occt()), 4000.0);
  CHECK(flat->face_count() == 6);
}

// A hexagonal tile 20 mm across its flats, flats square to x, centred at
// (x, 5), 2 thick from z = 0.
TopoDS_Shape tile(double x) {
  const double a = 20.0 / std::sqrt(3.0);
  BRepBuilderAPI_MakePolygon outline;
  for (int k = 0; k < 6; ++k) {
    const double angle = kPi / 6.0 + k * kPi / 3.0;
    outline.Add(gp_Pnt(x + a * std::cos(angle), 5.0 + a * std::sin(angle), 0.0));
  }
  outline.Close();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(0, 0, 2)).Shape();
}

// (mitcad#5420, GitHub #1739's case) A row of ten hexagonal tiles flat to
// flat, 200 mm from x = 0, joined into one body, wrapped once round at
// R = 200 / 2 pi: one valid closed ring without the row's two end faces,
// of the volume the map's stretch gives (the plan's area times
// 2 + 2 / R).
void test_tile_ring() {
  TopoDS_Shape row = tile(10.0);
  for (int i = 1; i < 10; ++i) {
    row = BRepAlgoAPI_Fuse(row, tile(10.0 + 20.0 * i)).Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(row, true, true, false);
  unify.Build();
  row = unify.Shape();
  std::vector<g::Shape::NamedFace> names;
  for (TopExp_Explorer f(row, TopAbs_FACE); f.More(); f.Next()) {
    const gp_Dir n = BRepAdaptor_Surface(TopoDS::Face(f.Current())).Plane().Axis().Direction();
    const char* name = n.IsParallel(gp::DZ(), 1e-9) ? "T:flat" : n.IsParallel(gp::DX(), 1e-9) ? "T:end" : "T:side";
    names.push_back({f.Current(), {name}});
  }
  const g::ShapePtr flat = std::make_shared<g::Shape>(row, names);
  CHECK(flat->find_faces("T:end").size() == 2);
  const double radius = 200.0 / (2.0 * kPi);
  g::WrapBodySpec spec = below(radius);
  spec.origin = {100, 0, 0};
  spec.full_turn = true;
  const g::ShapePtr ring = g::wrap_body(*flat, spec);
  CHECK(ring != nullptr);
  if (!ring) {
    return;
  }
  CHECK(BRepCheck_Analyzer(ring->occt()).IsValid());
  CHECK(solids(ring->occt()) == 1);
  CHECK(ring->find_faces("T:end").empty());
  CHECK(ring->find_faces("wrap:split").empty());
  const double plan = 10.0 * 200.0 * std::sqrt(3.0);
  CHECK_NEAR_TOL(volume(ring->occt()), plan * (2.0 + 2.0 / radius), 1e-5);
}

// (mitcad#5803, MitCad Cloud report 2249's case) A ring wrapped again: the
// plate with its hole bent round the axis along y at R = 120 / 2 pi (a
// sixth of a turn), six copies of it turned about that axis and joined
// into one ring, the faces on one surface merged (as Combine's join does:
// the bottoms and tops whole cylinders, the sides whole annuli), then the
// ring bent once more, round an axis along z 120 from the plane x = 0
// through its middle (across the second axis is y, the ring's width; the
// ring reaches 21 on both sides of the plane). One valid solid with every
// face of the ring under its name once, of the volume the map's stretch
// gives (the ring's volume times 1 + h / R at its centroid's h); the ring
// as it was.
void test_ring_wrapped_again() {
  const double first = 120.0 / (2.0 * kPi);
  const g::ShapePtr tile = g::wrap_body(*plate(6.0), below(first));
  CHECK(tile != nullptr);
  if (!tile) {
    return;
  }
  TopoDS_Shape joined = tile->occt();
  for (int k = 1; k < 6; ++k) {
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, -first), gp::DY()), k * kPi / 3.0);
    joined = BRepAlgoAPI_Fuse(joined, BRepBuilderAPI_Transform(tile->occt(), turn, true).Shape()).Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(joined, true, true, false);
  unify.Build();
  joined = unify.Shape();
  CHECK(BRepCheck_Analyzer(joined).IsValid());
  CHECK(solids(joined) == 1);
  std::vector<g::Shape::NamedFace> names;
  int count = 0;
  for (TopExp_Explorer f(joined, TopAbs_FACE); f.More(); f.Next()) {
    names.push_back({f.Current(), {"R:" + std::to_string(count++)}});
  }
  const g::ShapePtr ring = std::make_shared<g::Shape>(joined, names);
  const double before = volume(ring->occt());
  GProp_GProps props;
  BRepGProp::VolumeProperties(ring->occt(), props);
  const double radius = 120.0;
  g::WrapBodySpec spec;
  spec.origin = {0, 0, 0};
  spec.along = {0, 0, 1};
  spec.away = {1, 0, 0};
  spec.radius = radius;
  const g::ShapePtr again = g::wrap_body(*ring, spec);
  CHECK(again != nullptr);
  if (!again) {
    return;
  }
  CHECK(BRepCheck_Analyzer(again->occt()).IsValid());
  CHECK(solids(again->occt()) == 1);
  CHECK(again->face_count() == ring->face_count());
  int lost = 0;
  for (int i = 0; i < count; ++i) {
    if (again->find_faces("R:" + std::to_string(i)).size() != 1) {
      ++lost;
    }
  }
  if (lost != 0) {
    std::printf("wrap_body ring wrapped again: %d of %d faces not found once by their names\n", lost, count);
  }
  CHECK(lost == 0);
  CHECK_NEAR_TOL(volume(again->occt()), before * (1.0 + props.CentreOfMass().X() / radius), 1e-5);
  CHECK_NEAR(volume(ring->occt()), before);
  CHECK(ring->face_count() == count);
}

// (mitcad#5420) Two strips 100 across side by side, wrapped at the radius
// 200 / 2 pi their combined width gives: each half a ring, the first's
// start and the second's end meeting without a gap (both have the corner
// at the angle pi); 180 degrees of one strip 200 across: half a ring.
void test_meeting_ends() {
  const double radius = 200.0 / (2.0 * kPi);
  const g::ShapePtr left = g::wrap_body(*plate(0.0, -100.0, 100.0), below(radius));
  const g::ShapePtr right = g::wrap_body(*plate(0.0, 0.0, 100.0), below(radius));
  CHECK(left != nullptr && right != nullptr);
  if (!left || !right) {
    return;
  }
  for (const g::ShapePtr& half : {left, right}) {
    CHECK(BRepCheck_Analyzer(half->occt()).IsValid());
    CHECK(solids(half->occt()) == 1);
    CHECK_NEAR(volume(half->occt()), 5.0 * kPi * (4.0 * radius + 4.0));
    // (x, z) = (R sin pi, -R + R cos pi) on the bottom, at y = 0.
    CHECK(has_vertex(half->occt(), gp_Pnt(radius * std::sin(kPi), 0.0, -radius + radius * std::cos(kPi))));
  }
  const double wide = 200.0 / kPi;
  const g::ShapePtr half = g::wrap_body(*plate(0.0, -100.0, 200.0), below(wide));
  CHECK(half != nullptr);
  if (half) {
    CHECK(BRepCheck_Analyzer(half->occt()).IsValid());
    CHECK_NEAR(volume(half->occt()), 5.0 * kPi * (4.0 * wide + 4.0));
    CHECK(half->face_count() == 6);
  }
}

void test_refusals() {
  const g::ShapePtr flat = plate();
  // The axis 1 above the bottom, inside the plate: the top reaches past it.
  g::WrapBodySpec inside = below(1.0);
  inside.away = {0, 0, -1};
  CHECK(throws_with([&] { (void)g::wrap_body(*flat, inside); }, "reaches the axis"));
  // 20 across, 2 pi 3 = 18.85 round.
  CHECK(throws_with([&] { (void)g::wrap_body(*flat, below(3.0)); }, "past one full turn"));
  g::WrapBodySpec slanted = below(50.0);
  slanted.along = {0, 1, 0.1};
  CHECK(throws_with([&] { (void)g::wrap_body(*flat, slanted); }, "not parallel"));
  CHECK(throws_with([&] { (void)g::wrap_body(*flat, below(0.0)); }, "lies on the neutral face"));
  // A full turn asked for a body 20 across at R = 50 (mitcad#5420).
  g::WrapBodySpec not_round = below(50.0);
  not_round.full_turn = true;
  CHECK(throws_with([&] { (void)g::wrap_body(*flat, not_round); }, "does not go once round"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(wrap_body) {
  test::guarded("plate", test::test_plate);
  test::guarded("hole", test::test_hole);
  test::guarded("refusals", test::test_refusals);
  test::guarded("full turn", test::test_full_turn);
  test::guarded("tile ring", test::test_tile_ring);
  test::guarded("meeting ends", test::test_meeting_ends);
  test::guarded("ring wrapped again", test::test_ring_wrapped_again);
  if (test::failures == 0) {
    std::puts("test_wrap_body: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
