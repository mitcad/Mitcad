// SPDX-License-Identifier: MIT
// A draft of an extruded spline side that a hole breaks out through at the
// outline's closing point (mitcad#3724), on a design of the stress corpus
// rebuilt here from its dimensions.
//
// A closed spline through eight points (closing at (1200, 0)) extruded
// 1000 high, its top rim rounded with 64, and a blind hole of radius 75,
// 500 deep, centred 1124.99999 out on the x axis: the outline leans about
// 7 degrees at its closing point, so the hole's wall breaks out through the
// side in a slit 22.6 wide whose edge lies on the side's seam. Its side is
// drafted 3 degrees about the bottom face, so that the body narrows toward
// the top: the side moves into the hole and the slit widens to both sides
// of the seam, where the corner of the seam, the slit's edge and the hole's
// floor would have to become two. The geometry kernel's draft gave an
// invalid body ("the draft produced an invalid shape"), and taking the hole
// away to draft the body without it failed too: the plain prism left came
// out of the draft with no volume (its rims' vertex 2e-4 off the outline's
// closing point, its seam leaning within its tolerance; port patch 3755,
// mitcad#3755). The draft builds: the rounding and the hole taken away, the
// plain prism drafted, the hole cut again and the rim rounded again, one
// valid solid with the hole kept.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRep_Tool.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/tool.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

bool inside(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1.0e-7);
  return classifier.State() == TopAbs_IN;
}

int solid_count(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The largest tolerance of the shape's edges and vertices.
double max_tolerance(const Shape& shape) {
  double tolerance = 0.0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_EDGE); it.More(); it.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Edge(it.Current())));
  }
  for (TopExp_Explorer it(shape.occt(), TopAbs_VERTEX); it.More(); it.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
  }
  return tolerance;
}

// The faces whose names begin with `prefix`.
int faces_from(const Shape& shape, const std::string& prefix) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const NameList& names = shape.face_names(i);
    if (std::any_of(names.begin(), names.end(),
                    [&](const std::string& name) { return name.rfind(prefix, 0) == 0; })) {
      ++count;
    }
  }
  return count;
}

// The sketch's closed fitted spline through (1200, 0), (909, 606),
// (0, 720), (-909, 606), (-1200, 0), (-789, -526), (0, -880),
// (789, -526), as MitCad stores it (mitcad#3724): a clamped cubic
// B-spline starting and ending at (1200, 0), its knots the chord-length
// parameters, its poles solved with the same first and second derivatives
// at both ends (core/solver's interpolation). It leans about 7 degrees at
// (1200, 0), so the hole below breaks out on the side's -y side. (OCCT's
// periodic interpolation through the same points and parameters starts
// leaning the other way: the hole then left a slit of 5.3 on the +y side,
// the cut a sliver, and the draft failed elsewhere.)
Region outline() {
  Segment spline;
  spline.name = "c9";
  spline.kind = SegmentKind::BSpline;
  spline.degree = 3;
  spline.periodic = false;
  spline.knots = {0.0,
                  0.10770871942787719,
                  0.254491186855305,
                  0.40127365428273276,
                  0.50898237371061,
                  0.6159352952407158,
                  0.7544911868553049,
                  0.8930470784698942,
                  1.0};
  spline.multiplicities = {4, 1, 1, 1, 1, 1, 1, 1, 4};
  spline.poles = {{1200.0, 0.0},
                  {1227.0158415171231, 213.88474021993488},
                  {904.4365765387262, 831.3554210933431},
                  {0.0, 655.7737151078854},
                  {-904.4365765387261, 831.3554210933431},
                  {-1362.58358058421, -45.6145929186342},
                  {-741.4372111166309, -592.5140758570544},
                  {0.0, -1042.2461859354669},
                  {741.4372111166298, -592.5140758570546},
                  {1173.1737301009773, -212.38389945344719},
                  {1200.0, 0.0}};
  spline.start = spline.end = gp_Pnt2d(1200.0, 0.0);
  Region region;
  region.name = "r{c9}";
  region.loops.push_back(Loop{{spline}});
  return region;
}

ShapePtr combined(BooleanOp op, const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(op, {&target}, tool);
  if (result.pieces.size() != 1) {
    throw std::runtime_error("the boolean gave " + std::to_string(result.pieces.size()) + " pieces");
  }
  return result.pieces.front().shape;
}

ShapePtr cylinder(const std::string& feature, double x, double y, double z, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(x, y, z);
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

void test_hole_breaking_out_at_the_closing_point() {
  ExtrudeSpec spec;
  spec.feature = "F2";
  spec.regions = {outline()};
  spec.start = 0;
  spec.end = 1000;
  const ShapePtr prism = extrude(spec);
  const ShapePtr rounded = fillet("F3", *prism, {"E{F2:end(r{c9})|F2:side(c9)}"}, 64);
  const ShapePtr body = combined(BooleanOp::Cut, *rounded, *cylinder("F4", 1124.99999, 0, 500, 75, 500));
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK(solid_count(*body) == 1);
  // The model's volumes of the stress item: the extrusion, the rounding
  // and the hole (which takes out all but the slit's sliver of its
  // 8.84e6).
  const double extruded = mass_properties(*prism).volume;
  const double holed = mass_properties(*body).volume;
  CHECK(std::abs(extruded - 3006280158.29) < 1.0e-4 * extruded);
  CHECK(mass_properties(*rounded).volume - holed > 8.5e6);
  // The hole breaks out through the side on its -y side of the closing
  // point (the side runs through about (1198.5, -10) there, the hole's
  // wall through (1199.33, -10)), with material beside it.
  CHECK(!inside(*body, gp_Pnt(1100, 0, 700)));
  CHECK(!inside(*body, gp_Pnt(1198, -10, 700)));
  CHECK(inside(*body, gp_Pnt(1100, -100, 700)));
  CHECK(inside(*body, gp_Pnt(1100, 0, 300)));

  DraftSpec draft_spec;
  draft_spec.faces = {"F2:side(c9)"};
  draft_spec.plane = Tool::of_face(body, "F2:start(r{c9})");
  draft_spec.angle = 3.0 * kPi / 180.0;
  ShapePtr result;
  std::string refusal;
  try {
    result = draft("F5", *body, draft_spec);
  } catch (const std::exception& error) {
    refusal = error.what();
  }
  if (!result) {
    std::printf("  refused: %s\n", refusal.c_str());
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solid_count(*result) == 1);
  // The hole stays, and the side runs in by 26.2 at half height away from
  // it.
  CHECK(faces_from(*result, "F4:") >= 1);
  CHECK(!inside(*result, gp_Pnt(1100, 0, 800)));
  CHECK(!inside(*result, gp_Pnt(1150, -10, 700)));
  CHECK(inside(*result, gp_Pnt(1100, -100, 700)));
  CHECK(inside(*result, gp_Pnt(1100, 0, 300)));
  CHECK(!inside(*result, gp_Pnt(-1190, 0, 500)));
  CHECK(inside(*result, gp_Pnt(-1165, 0, 500)));
  // The rounding made again along the drafted rim.
  CHECK(faces_from(*result, "F3:") >= 1);
  // The hole takes out of the drafted body what of it lies inside the
  // drafted side: less than its whole 8.84e6 (the side has moved into it),
  // more than half of it (the side moves in by 26.2 at the hole's floor
  // and by 52.4 at the top).
  DraftSpec plain_spec = draft_spec;
  plain_spec.plane = Tool::of_face(rounded, "F2:start(r{c9})");
  const ShapePtr unholed = draft("F5", *rounded, plain_spec);
  const double taken = mass_properties(*unholed).volume - mass_properties(*result).volume;
  std::printf("  drafted: %.0f without the hole, %.0f with it (taken %.0f)\n", mass_properties(*unholed).volume,
              mass_properties(*result).volume, taken);
  CHECK(taken > 4.0e6);
  CHECK(taken < 8.84e6);
  // No tolerance grown past the import's geometric tolerance to hold it.
  CHECK(max_tolerance(*result) < 0.01);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_hole_on_seam) {
  test::guarded("hole breaking out at the closing point", test::test_hole_breaking_out_at_the_closing_point);
  if (test::failures == 0) {
    std::puts("test_draft_hole_on_seam: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
