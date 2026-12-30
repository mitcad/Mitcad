// SPDX-License-Identifier: MIT
// The merge of a spiral stair's slabs and treads (mitcad#400): OCCT's face
// merge of a ring of cylinder pieces cut through from one end to the other,
// with the port's patch 0680. And a flat ring joined to each end of a
// rectangular-wire spring of the ring's own radii (mitcad#7894).

#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BOPAlgo_PaveFiller.hxx>
#include <BOPDS_DS.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/query.hpp"
#include "bundled_test.hpp"

namespace {

using namespace mitcad::geometry;
using test::kPi;

// The stair: the slabs inside its inner cylinder, the treads between the
// cylinders, each tread a step of 4.5 degrees and 170 mm above the one
// before, 250 mm thick as the slabs.
constexpr double kInner = 5100.0;
constexpr double kOuter = 6050.0;
constexpr double kStep = kPi / 40.0;
constexpr double kRise = 170.0;
constexpr double kThickness = 250.0;

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer ex(shape, type); ex.More(); ex.Next()) {
    ++n;
  }
  return n;
}

// The faces of the shape on a cylinder of the radius.
int faces_on_cylinder(const TopoDS_Shape& shape, double radius) {
  int n = 0;
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(ex.Current()));
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - radius) < 1e-6) {
      ++n;
    }
  }
  return n;
}

TopoDS_Shape fused(const std::vector<TopoDS_Shape>& shapes) {
  BRepAlgoAPI_Fuse fuse;
  NCollection_List<TopoDS_Shape> arguments;
  NCollection_List<TopoDS_Shape> tools;
  arguments.Append(shapes.front());
  for (std::size_t i = 1; i < shapes.size(); ++i) {
    tools.Append(shapes[i]);
  }
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.SetRunParallel(true);
  fuse.Build();
  CHECK(fuse.IsDone() && !fuse.HasErrors());
  return fuse.Shape();
}

// OCCT's shapes, without Mitcad's: a slab whose rim is four quarters (a
// sketch's circle split by its lines), and a tread revolved over a step.
TopoDS_Shape quarter_slab(double z) {
  std::vector<TopoDS_Shape> quarters;
  for (int k = 0; k < 4; ++k) {
    gp_Ax2 axes(gp_Pnt(0, 0, z), gp_Dir(0, 0, 1), gp_Dir(std::cos(k * kPi / 2.0), std::sin(k * kPi / 2.0), 0));
    quarters.push_back(BRepPrimAPI_MakeCylinder(axes, kInner, kThickness, kPi / 2.0).Shape());
  }
  return fused(quarters);
}

TopoDS_Shape revolved_tread(double angle, double z) {
  const gp_Dir out(std::cos(angle), std::sin(angle), 0);
  const auto at = [&](double radius, double height) {
    return gp_Pnt(out.X() * radius, out.Y() * radius, height);
  };
  BRepBuilderAPI_MakePolygon section(at(kInner, z), at(kOuter, z), at(kOuter, z + kThickness),
                                     at(kInner, z + kThickness), true);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(section.Wire(), true).Face();
  return BRepPrimAPI_MakeRevol(face, gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), kStep).Shape();
}

// OCCT's face merge after the union, as the booleans run it.
TopoDS_Shape merged(const TopoDS_Shape& shape) {
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, false);
  unify.SetSafeInputMode(true);
  unify.Build();
  return unify.Shape();
}

void test_merge_of_a_ring_cut_through_from_end_to_end() {
  // Two slabs (z -80 to 170 and 90 to 340) and the first two treads on
  // their rim: the first from the bottom of the rim, the second up to its
  // top, one step on. The treads' inner sides cut the slabs' rim through
  // from end to end; what is left of it reaches from the second tread round
  // to the first, the whole period, without winding round the cylinder. A
  // third tread half a turn on, within the rim's height, is a hole in it.
  // Port patch 0680: the merge built the rim's pieces into a face with
  // seams it used once, left pieces under it and was invalid; the rim is
  // now one face without a seam (mitcad#400).
  const std::vector<TopoDS_Shape> parts{quarter_slab(-80.0), quarter_slab(-80.0 + kRise),
                                        revolved_tread(0.0, -80.0), revolved_tread(kStep, -80.0 + kRise),
                                        revolved_tread(kPi, 0.0)};
  const TopoDS_Shape stair = fused(parts);
  CHECK(BRepCheck_Analyzer(stair).IsValid());
  CHECK(faces_on_cylinder(stair, kInner) > 10);
  const TopoDS_Shape result = merged(stair);
  CHECK(BRepCheck_Analyzer(result).IsValid());
  CHECK(count(result, TopAbs_SOLID) == 1);
  CHECK(faces_on_cylinder(result, kInner) == 1);
  CHECK_NEAR_TOL(volume(result), volume(stair), 1e-9);
}

// A spring of rectangular wire, 2.2 x 6.5 mm between the radii 2.6 and 4.8,
// and a flat ring of those radii and the wire's height joined to its start
// and to its end, each half the wire's height beyond it, as a ground
// spring's ends are drawn. The wire's sides along the axis lie on the ring's
// cylinders: swept, they were B-splines weaving about them by up to 1e-6 mm,
// more than the faces' tolerance, and the join was refused (mitcad#7894);
// they are those cylinders now, one face each over all the turns. OCCT then
// lost its way at the cylinders' seam, up the turns beyond the ring (port
// patch 7894): the join stretched a corner by millimetres.
void test_rings_on_the_ends_of_a_spring() {
  constexpr double kIn = 2.6;
  constexpr double kOut = 4.8;
  constexpr double kHeight = 6.5;
  constexpr double kPitch = 12.695652173913043;
  const double squares = kOut * kOut - kIn * kIn;
  const auto ring = [&](const char* feature, double z) {
    ExtrudeSpec spec;
    spec.feature = feature;
    spec.regions = {circle_region(0, 0, kOut)};
    spec.regions.front().loops.push_back(circle_region(0, 0, kIn).loops.front());
    spec.start = z;
    spec.end = z + kHeight;
    return extrude(spec);
  };
  // The wire within a ring's height: it leaves the ring as it rises, from
  // half its height to none, so its height there falls evenly with the turn.
  const double common = squares / 2.0 * (kHeight / 2.0) * (kHeight / 2.0) / 2.0 * 2.0 * kPi / kPitch;
  const double added = kPi * squares * kHeight - common;
  for (const int turns : {3, 23}) {
    HelixSweepSpec spec;
    spec.feature = "F2";
    spec.frame.x_axis = gp_Dir(1, 0, 0);
    spec.frame.y_axis = gp_Dir(0, 0, 1);
    spec.regions = {rectangle_region(kIn, kHeight / 2.0, kOut - kIn, kHeight)};
    spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
    spec.pitch = kPitch;
    spec.revolutions = turns;
    ShapePtr body = helix_sweep(spec);
    double expected = squares / 2.0 * kHeight * 2.0 * kPi * turns;
    CHECK(body->face_count() == 6);
    CHECK(faces_on_cylinder(body->occt(), kIn) == 1 && faces_on_cylinder(body->occt(), kOut) == 1);
    CHECK_NEAR_TOL(mitcad::geometry::volume(*body), expected, 1e-6);
    for (const auto& [feature, z] : {std::pair{"F3", 0.0}, std::pair{"F4", kPitch * turns + kHeight}}) {
      const BooleanResult joined = boolean(BooleanOp::Join, {body.get()}, *ring(feature, z));
      CHECK(joined.pieces.size() == 1);
      if (joined.pieces.size() != 1) {
        break;
      }
      body = joined.pieces.front().shape;
      expected += added;
      CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
      CHECK(count(body->occt(), TopAbs_SOLID) == 1 && count(body->occt(), TopAbs_SHELL) == 1);
      CHECK_NEAR_TOL(mitcad::geometry::volume(*body), expected, 1e-6);
    }
  }
}

} // namespace

MITCAD_BUNDLED_TEST(helical_joins) {
  test::guarded("merge of a ring cut through from end to end", test_merge_of_a_ring_cut_through_from_end_to_end);
  test::guarded("rings on the ends of a spring", test_rings_on_the_ends_of_a_spring);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("helical joins: all checks passed\n");
  return 0;
}
