// SPDX-License-Identifier: MIT
// A plate whose corner cuts are rounded to a full round, shelled 2 mm inside
// with Sharp joins and its four end faces open (mitcad#3599, feedback
// reports #1243 and #1262).
//
// The reported sequence: a plate 80 x 80 x 20 from z = 0, its four corners
// cut through by cylinders of 30 about the corners' upright axes, the eight
// curved top and bottom edges of the cuts rounded with 10 (half the
// thickness: the roundings of a cut meet at mid height, its side face is
// gone), then Shell with the four planar end faces (between two cuts, at
// x = +-40 and y = +-40) removed, Tangent Chain on, inside 2, Sharp.
//
// The plate's top meets each end face only in a point, the tip of a cusp
// between two roundings, and joins its neighbours only along smooth edges.
// The geometry kernel's thick solid with sharp joins did not build the
// loops of such a face again from the images of its edges that the
// roundings had cut where they meet the end faces, the inside of the wall
// was not sewn along them and the shell failed ("the offset faces do not
// close up"). Port patch 3599 builds it.
//
// The result: one valid solid, hollow through all four ends, the wall 2
// thick under the top and round each arm, the cavity the body less the
// wall to within 1 % of the exact full round's (the plate 16 high from
// z = 2 less the corners' cylinders of 40 less the tori (40, 8), built here
// by hand; the fillet may
// build the rounding 0.1 % smaller, where the geometry kernel's fillet
// cannot take the side face away exactly), no note of a missing wall, and
// the top's name kept on the outside of the wall.
//
// The same plate with its cuts rounded exactly (built by hand: the
// corners' cylinders of 40 less the tori (40, 10) cut away), as a stored
// body: the same, the cavity the exact one to 0.001 mm3.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <GProp_GProps.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 2.0;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

int solids_of(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

ShapePtr box(const std::string& feature, const gp_Pnt& corner, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Box;
  spec.frame.origin = corner;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

ShapePtr cylinder(const std::string& feature, const gp_Pnt& base, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame.origin = base;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

// The one piece of a cut, or null.
ShapePtr cut_one(const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(BooleanOp::Cut, {target.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

const double kCorners[4][2] = {{40, 40}, {-40, 40}, {-40, -40}, {40, -40}};

// The plate from z = z0, h high, less at each corner the cylinder of 40
// less the torus (40, r) at mid height, r = h / 2 (OCCT alone): with
// (0, 20, 10) the plate whose cuts of 30 are rounded with 10 on both sides,
// exactly; (2, 16, 8) its exact cavity hollowed 2 inside (the inside of the
// wall along a rounding is the torus about the same axis circle, 2 smaller
// across).
TopoDS_Shape exact_plate(double z0, double h, double r) {
  TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-40, -40, z0), 80, 80, h).Shape();
  for (const auto& c : kCorners) {
    const TopoDS_Shape round =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(c[0], c[1], z0), gp::DZ()), 40, h).Shape();
    const TopoDS_Shape torus =
        BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(c[0], c[1], z0 + h / 2), gp::DZ()), 40, r).Shape();
    const TopoDS_Shape tool = BRepAlgoAPI_Cut(round, torus).Shape();
    plate = BRepAlgoAPI_Cut(plate, tool).Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(plate);
  unify.Build();
  return unify.Shape();
}

TopoDS_Shape exact_cavity() { return exact_plate(2, 16, 8); }

// The shell's spec with the body's four planar end faces removed, and the
// top's name.
ShellSpec ends_open(const Shape& body, std::string& top) {
  ShellSpec spec;
  spec.inside = kWall;
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (surface.GetType() != GeomAbs_Plane || body.face_names(f).empty()) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body.face(f), props);
    const gp_Pnt c = props.CentreOfMass();
    if (std::abs(std::abs(c.X()) - 40) < 1e-6 || std::abs(std::abs(c.Y()) - 40) < 1e-6) {
      spec.faces.push_back(body.face_names(f).front());
    } else if (std::abs(c.Z() - 20) < 1e-6) {
      top = body.face_names(f).front();
    }
  }
  return spec;
}

// The checks of a shelled plate: one valid solid, hollow along each arm to
// its open end, the walls 2 thick, the cavity within `margin` of the exact
// one, no note, the top's name kept.
void check_shelled(const char* what, const Shape& body, const ShellSpec& spec, const std::string& top,
                   double margin) {
  CHECK(spec.faces.size() == 4);
  CHECK(!top.empty());
  ShapePtr result;
  try {
    result = shell("F7", body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the shell failed: %s\n", what, error.what());
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "%s: note: %s\n", what, note.c_str());
  }
  CHECK(result->notes().empty());
  const TopoDS_Shape& wall = result->occt();
  CHECK(solids_of(wall) == 1);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  // The top's wall 2 thick, hollow beneath it and along each arm to its
  // open end, the wall round the arm's end a ring from 8 to 10.
  CHECK(in_solid(wall, gp_Pnt(0, 0, 19)));
  CHECK(!in_solid(wall, gp_Pnt(0, 0, 17)));
  for (const auto& d : {gp_Pnt(1, 0, 0), gp_Pnt(-1, 0, 0), gp_Pnt(0, 1, 0), gp_Pnt(0, -1, 0)}) {
    CHECK(!in_solid(wall, gp_Pnt(39 * d.X(), 39 * d.Y(), 10)));
    CHECK(in_solid(wall, gp_Pnt(39.9 * d.X(), 39.9 * d.Y(), 19)));
    CHECK(!in_solid(wall, gp_Pnt(39.9 * d.X(), 39.9 * d.Y(), 17.5)));
  }
  // Across each cut at mid height, from the corner's axis: the body's
  // surface at 30, the inside of the wall at 32 (the torus (40, 8) about the
  // rounding's own axis circle), the wall 2 thick.
  for (const auto& c : kCorners) {
    const auto at = [&](double d) {
      const double k = 1.0 - d / (40.0 * std::sqrt(2.0));
      return gp_Pnt(c[0] * k, c[1] * k, 10);
    };
    CHECK(!in_solid(wall, at(29.9)));
    CHECK(in_solid(wall, at(30.1)));
    CHECK(in_solid(wall, at(31.9)));
    CHECK(!in_solid(wall, at(32.1)));
  }
  const double hollow = volume_of(body.occt()) - volume_of(wall);
  const double exact = volume_of(exact_cavity());
  std::printf("%s: hollow %.3f mm3, exact cavity %.3f mm3\n", what, hollow, exact);
  CHECK(std::abs(hollow - exact) < margin);
  // The top keeps its name on the outside of the wall.
  CHECK(!result->find_faces(top).empty());
}

void test_full_round_plate_shelled_with_its_ends_open() {
  ShapePtr plate = box("F1", gp_Pnt(-40, -40, 0), 80, 80, 20);
  int n = 0;
  for (const auto& c : kCorners) {
    plate = cut_one(plate, cylinder("F" + std::to_string(2 + n++), gp_Pnt(c[0], c[1], 0), 30, 20));
  }
  CHECK(plate != nullptr);
  if (!plate) {
    return;
  }
  // The cuts' curved top and bottom edges, rounded with 10.
  std::vector<std::string> curved;
  for (int e = 0; e < plate->edge_count(); ++e) {
    const BRepAdaptor_Curve curve(plate->edge(e));
    const double z = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Z();
    if (curve.GetType() == GeomAbs_Circle && (std::abs(z) < 1e-6 || std::abs(z - 20) < 1e-6)) {
      curved.push_back(plate->edge_name(e));
    }
  }
  CHECK(curved.size() == 8);
  ShapePtr body;
  try {
    body = fillet("F6", *plate, curved, 10.0);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the fillet failed: %s\n", error.what());
  }
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  std::string top;
  const ShellSpec spec = ends_open(*body, top);
  // (The rounding may be built 0.1 % smaller: the cavity within 1 %.)
  check_shelled("the reported sequence", *body, spec, top, 0.01 * volume_of(exact_cavity()));
}

// The plate with its cuts rounded exactly (a stored body, as a design brings
// it): the top meets each end face only at the tip of a cusp between two
// roundings, the case of port patch 3599. The cavity is the exact one.
void test_exact_full_round_plate_shelled_with_its_ends_open() {
  const TopoDS_Shape solid = exact_plate(0, 20, 10);
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  std::vector<Shape::NamedFace> named;
  int i = 0;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    named.push_back({it.Current(), {"T:f" + std::to_string(i++)}});
  }
  const Shape body(solid, named);
  std::string top;
  const ShellSpec spec = ends_open(body, top);
  check_shelled("the exact full round", body, spec, top, 1e-3);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_full_round_ends_open) {
  test::guarded("test_full_round_plate_shelled_with_its_ends_open",
                test::test_full_round_plate_shelled_with_its_ends_open);
  test::guarded("test_exact_full_round_plate_shelled_with_its_ends_open",
                test::test_exact_full_round_plate_shelled_with_its_ends_open);
  if (test::failures == 0) {
    std::puts("test_shell_full_round_ends_open: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
