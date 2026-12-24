// SPDX-License-Identifier: MIT
// Port patch 6103 (mitcad#6103): the vertex of an edge crossing a face at a
// shallow angle is put on the faces' section curve that ends at that edge.
//
// A ring (a torus joined with a plain cylinder, the collar) whose torus face
// shape healing made anew from its outline without its seams: the healing
// puts the seams opposite the collar's opening, the one round the tube an
// approximated curve up to 8.4e-6 mm off the torus (tolerance 1e-5 mm). A
// coaxial pin a little wider than the ring's eye crosses that seam at 4 to
// 14 degrees, so the seam's own crossing lies up to 3.6e-5 mm along it from
// the end of the faces' section circle. Without the patch the circle got a
// vertex of its own there, the faces were not split, and Common, Cut and
// Fuse came out without the overlap and without an error: at +0.02 (35/10),
// +0.1, +0.2 (both rings) and +0.3 (35/10) over the eye. The collar does not
// reach the pin: the overlap is that of the pin and the torus.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <optional>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_HSequence.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_FreeBounds.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeFix_Face.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = test::kPi;

struct Ring {
  double radius; // of the ring's middle circle
  double tube;
  double collar; // the collar's radius
  double height; // and height
};

// The ring's axis along y, its lowest point at the origin.
gp_Ax2 axis(const Ring& ring, double y) {
  return gp_Ax2(gp_Pnt(0.0, y, ring.radius + ring.tube), gp_Dir(0.0, 1.0, 0.0), gp_Dir(1.0, 0.0, 0.0));
}

TopoDS_Shape combined(BRepAlgoAPI_BooleanOperation&& operation, const TopoDS_Shape& object, const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(object);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.Build();
  CHECK(operation.IsDone() && !operation.HasErrors());
  return operation.IsDone() ? operation.Shape() : TopoDS_Shape();
}

// The joined ring, its torus face healed from its outline without its seams.
std::optional<TopoDS_Shape> healed_ring(const Ring& ring) {
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(axis(ring, 0.0), ring.radius, ring.tube).Shape();
  const TopoDS_Shape collar = BRepPrimAPI_MakeCylinder(ring.collar, ring.height).Shape();
  ShapeUpgrade_UnifySameDomain unify(combined(BRepAlgoAPI_Fuse(), torus, collar), true, true, false);
  unify.Build();
  const TopoDS_Shape joined = unify.Shape();
  for (TopExp_Explorer it(joined, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current().Oriented(TopAbs_FORWARD));
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Torus) {
      continue;
    }
    const occ::handle<NCollection_HSequence<TopoDS_Shape>> edges = new NCollection_HSequence<TopoDS_Shape>();
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      if (!BRep_Tool::IsClosed(TopoDS::Edge(e.Current()), face)) {
        edges->Append(e.Current());
      }
    }
    const occ::handle<NCollection_HSequence<TopoDS_Shape>> wires =
        ShapeAnalysis_FreeBounds::ConnectEdgesToWires(edges, Precision::Confusion(), true);
    TopLoc_Location location;
    BRep_Builder builder;
    TopoDS_Face bare;
    builder.MakeFace(bare, BRep_Tool::Surface(face, location), location, BRep_Tool::Tolerance(face));
    for (const TopoDS_Shape& wire : *wires) {
      builder.Add(bare, wire);
    }
    ShapeFix_Face fix(bare);
    fix.SetContext(new ShapeBuild_ReShape());
    fix.Perform();
    const occ::handle<ShapeBuild_ReShape> reshape = new ShapeBuild_ReShape();
    reshape->Replace(face, fix.Result());
    return reshape->Apply(joined);
  }
  return std::nullopt;
}

// What a coaxial pin of radius `radius` shares with the torus: cylindrical
// shells of the tube, r = ring.radius - tube cos(t).
double shared(const Ring& ring, double radius) {
  constexpr int kSteps = 20000;
  const double end = std::acos((ring.radius - radius) / ring.tube);
  double sum = 0.0;
  for (int i = 0; i < kSteps; ++i) {
    const double t = end * (i + 0.5) / kSteps;
    const double s = ring.tube * std::sin(t);
    sum += (ring.radius - ring.tube * std::cos(t)) * 2.0 * s * s;
  }
  return 2.0 * kPi * sum * end / kSteps;
}

void test_a_pin_crossing_a_healed_seam_at_a_shallow_angle_overlaps_the_ring() {
  for (const Ring& ring : {Ring{17.5, 5.0, 12.5, 8.0}, Ring{14.0, 4.0, 10.0, 6.0}}) {
    const std::optional<TopoDS_Shape> body = healed_ring(ring);
    CHECK(body.has_value());
    if (!body) {
      continue;
    }
    CHECK(port::valid(*body));
    // The case: a seam off its torus by more than the kernel's own tolerance.
    double loosest = 0.0;
    for (TopExp_Explorer e(*body, TopAbs_EDGE); e.More(); e.Next()) {
      loosest = std::max(loosest, BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
    }
    CHECK(loosest > 5.0e-6);
    const double volume = port::volume_of(*body);
    for (const double over : {0.02, 0.1, 0.2, 0.3, 0.5}) {
      const double radius = ring.radius - ring.tube + over / 2.0;
      const TopoDS_Shape pin = BRepPrimAPI_MakeCylinder(axis(ring, -25.0), radius, 50.0).Shape();
      const double pin_volume = kPi * radius * radius * 50.0;
      const double expected = shared(ring, radius);
      const TopoDS_Shape common = combined(BRepAlgoAPI_Common(), *body, pin);
      const TopoDS_Shape cut = combined(BRepAlgoAPI_Cut(), *body, pin);
      const TopoDS_Shape fuse = combined(BRepAlgoAPI_Fuse(), *body, pin);
      const double kept = port::volume_of(common);
      const double removed = volume - port::volume_of(cut);
      const double once = volume + pin_volume - port::volume_of(fuse);
      std::printf("ring %g, pin +%g: %.6f mm3; common %.6f, cut %.6f, fuse %.6f\n", ring.radius, over, expected, kept,
                  removed, once);
      CHECK(port::valid(common) && port::valid(cut) && port::valid(fuse));
      CHECK(port::count_of(common, TopAbs_SOLID) == 1);
      CHECK(port::count_of(cut, TopAbs_SOLID) == 1);
      CHECK(port::count_of(fuse, TopAbs_SOLID) == 1);
      CHECK(std::abs(kept - expected) <= 1.0e-4 * expected);
      CHECK(std::abs(removed - expected) <= 1.0e-3 * expected + 1.0e-3);
      CHECK(std::abs(once - expected) <= 1.0e-3 * expected + 1.0e-3);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("6103", test_a_pin_crossing_a_healed_seam_at_a_shallow_angle_overlaps_the_ring);
