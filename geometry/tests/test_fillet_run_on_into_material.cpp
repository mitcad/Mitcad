// SPDX-License-Identifier: MIT
// A rounding that rolls on past its chain's end inside the body's material
// (mitcad#4231, after mitcad#4091).
//
// The case of a design in the import's corpus: a plate's rim chamfered on
// both sides, its two edges along the rim strip rounded 0.2. Where the
// chain ends, the rim strip ends at a face that continues it at a slight
// angle, and the chamfer goes on past the end. The ball between the
// chamfer and the rim strip rolls on there between the chamfer and that
// face until the face it rolls on has risen through it: 1.2 mm, six of the
// rounding's contacts past the chain's end, cutting a sliver off the corner
// between them, as the design's own file does. A refusal of any face the
// geometry kernel ran on past a contour's free end farther than 2.5 of the
// rounding's contacts (against a flap beside the body, mitcad#4091; taken
// out of dev again since) refused that rounding, and the design's import
// fell back there. Such a rounding is right and must build.
//
// Rebuilt here: a block 10 wide in x whose bottom (z = 0, y from -20 to 0)
// is continued at y = 0 by a face rising at 10 or 20 degrees; the bottom
// edge of the side at x = 5 (a spline with collinear poles, as the design's
// chain is splines, so that its distance is measured to the edge itself,
// not to a whole line) rounded 1. The rounding ends where the rising face
// cuts it, r / tan(angle) past the end (5.67 and 2.75, both beyond 2.5
// contacts): built, not refused; one valid solid with the one rounding
// face; that face reaching exactly so far past the end and lying in the
// block's material there; the material taken away exactly the
// quarter-round's corner along the edge plus the sliver past its end,
// r^2 (1 - pi/4) per unit of length and r^3 (5/6 - pi/4) / tan(angle).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "../src/util.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using mitcad::geometry::FilletSet;
using mitcad::geometry::import_body;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

constexpr double kPi = 3.14159265358979323846;
constexpr double kRadius = 1.0;
constexpr double kLength = 20.0; // the bottom's length, y from -20 to 0

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

int solids_of(const Shape& shape) {
  int n = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// The name of the body's edge whose middle (by parameter) lies nearest to p.
std::string edge_near(const Shape& body, const gp_Pnt& p) {
  std::string best;
  double nearest = 1e100;
  for (int i = 0; i < body.edge_count(); ++i) {
    const BRepAdaptor_Curve curve(body.edge(i));
    const double distance = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p);
    if (distance < nearest) {
      nearest = distance;
      best = body.edge_name(i);
    }
  }
  return best;
}

// The faces of the shape with a name that starts with `prefix`.
std::vector<int> faces_named(const Shape& shape, const std::string& prefix) {
  std::vector<int> found;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.compare(0, prefix.size(), prefix) == 0) {
        found.push_back(f);
        break;
      }
    }
  }
  return found;
}

// The block: its section in the plane x = -5 (the bottom a spline of
// collinear poles from y = -20 to 0 at z = 0, then the face rising at
// `degrees` to y = 20, the top at z = 10), extruded 10 along x.
ShapePtr block(double degrees) {
  const double rise = kLength * std::tan(degrees * kPi / 180.0);
  NCollection_Array1<gp_Pnt> poles(1, 3);
  poles.SetValue(1, gp_Pnt(-5, -kLength, 0));
  poles.SetValue(2, gp_Pnt(-5, -0.5 * kLength, 0));
  poles.SetValue(3, gp_Pnt(-5, 0, 0));
  const Handle(Geom_BezierCurve) bottom = new Geom_BezierCurve(poles);
  BRepBuilderAPI_MakePolygon rest;
  rest.Add(gp_Pnt(-5, 0, 0));
  rest.Add(gp_Pnt(-5, kLength, rise));
  rest.Add(gp_Pnt(-5, kLength, 10));
  rest.Add(gp_Pnt(-5, -kLength, 10));
  rest.Add(gp_Pnt(-5, -kLength, 0));
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(bottom).Edge());
  wire.Add(rest.Wire());
  const TopoDS_Face section = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return import_body(BRepPrimAPI_MakePrism(section, gp_Vec(10, 0, 0)).Shape(), "F1", 0);
}

// The rounding of the bottom edge at x = 5 with the face beyond the chain's
// end rising at `degrees`.
void check_rolls_on(double degrees) {
  std::printf("  the face beyond the end rising at %.0f degrees\n", degrees);
  const ShapePtr body = block(degrees);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string edge = edge_near(*body, gp_Pnt(5, -10, 0));
  FilletSet set;
  set.edges = {edge};
  set.radius = kRadius;
  ShapePtr rounded;
  try {
    rounded = mitcad::geometry::fillet("F2", *body, std::vector<FilletSet>{set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "    the rounding failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(rounded != nullptr);
  if (!rounded) {
    return;
  }
  CHECK(mitcad::geometry::detail::is_valid(rounded->occt()));
  CHECK(solids_of(*rounded) == 1);
  const std::vector<int> made = faces_named(*rounded, "F2:fillet(" + edge + ")");
  CHECK(made.size() == 1);
  CHECK(faces_named(*rounded, "F2:").size() == 1);
  const double past = kRadius / std::tan(degrees * kPi / 180.0);
  if (made.size() == 1) {
    const TopoDS_Face& face = rounded->face(made[0]);
    // How far past the chain's end (y = 0) the face reaches.
    Bnd_Box box;
    BRepBndLib::AddOptimal(face, box, false, false);
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    std::printf("    the rounding face reaches y = %.5f (r / tan: %.5f)\n", y1, past);
    CHECK_NEAR_TOL(y1, past, 1e-3);
    CHECK(y1 > 2.5 * kRadius);
    // Its points past the end lie in the block's material.
    BRepClass3d_SolidClassifier material(body->occt());
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const BRepAdaptor_Surface surface(face);
    const double tolerance = std::max(1e-4, BRep_Tool::Tolerance(face));
    // The same density along both parameters: the part past the end is a
    // tenth of the face's length along its spine, whichever parameter that is.
    constexpr int kSteps = 80;
    int beyond = 0;
    int out = 0;
    for (int i = 0; i <= kSteps; ++i) {
      for (int j = 0; j <= kSteps; ++j) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * i / kSteps, v0 + (v1 - v0) * j / kSteps);
        if (BRepClass_FaceClassifier(face, uv, 1e-9).State() != TopAbs_IN) {
          continue;
        }
        const gp_Pnt p = surface.Value(uv.X(), uv.Y());
        if (p.Y() < 0.5 * kRadius) {
          continue;
        }
        ++beyond;
        material.Perform(p, tolerance);
        if (material.State() != TopAbs_IN && material.State() != TopAbs_ON) {
          ++out;
          std::printf("    a point of the rounding past the end out of the block: (%.5f %.5f %.5f)\n", p.X(), p.Y(),
                      p.Z());
        }
      }
    }
    std::printf("    %d points of the rounding face past the end, %d of them out of the block\n", beyond, out);
    CHECK(beyond > 0);
    CHECK(out == 0);
  }
  // The material taken away: the corner along the edge less the quarter
  // round, and the sliver past the end under the rising face.
  const double exact =
    kLength * kRadius * kRadius * (1.0 - kPi / 4.0) + kRadius * kRadius * kRadius * (5.0 / 6.0 - kPi / 4.0) * past;
  const double taken = volume_of(body->occt()) - volume_of(rounded->occt());
  std::printf("    material taken away %.6f (exact %.6f)\n", taken, exact);
  CHECK_NEAR_TOL(taken, exact, 1e-3);
}

void test_rounding_rolls_on_past_its_end_into_the_material() {
  for (const double degrees : {10.0, 20.0}) {
    check_rolls_on(degrees);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_run_on_into_material) {
  test::guarded("test_rounding_rolls_on_past_its_end_into_the_material",
                test::test_rounding_rolls_on_past_its_end_into_the_material);
  if (test::failures == 0) {
    std::puts("test_fillet_run_on_into_material: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
