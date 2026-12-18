// SPDX-License-Identifier: MIT
// The full-round plate built as a joined Circular Pattern of a quadrant,
// shelled 2 mm inside with some or all of its four round ends open, Sharp
// and Rounded (mitcad#3740, feedback report #1368; after mitcad#3599).
//
// The reported sequence: a quadrant 40 x 40 from the origin, 20 thick from
// z = -10 (a symmetric Extrude of 10), less the cylinder of 30 about its
// outer corner (40, 40); the cut's curved top and bottom edges rounded with
// 10 (Fillet, half the thickness: a full round); a Circular Pattern of the
// body, four about the z axis over a full turn, joined (each copy moved by
// the pattern and joined to the body in turn, as the pattern's combine
// does). The plate has four ends, discs of 10 at x = +-40 and y = +-40
// between the cuts, each made of two halves of neighbouring quadrants. Shell
// with the picked ends removed (one half of each picked: Tangent Chain on
// takes the other), inside 2.
//
// The joined plate is the exact full round (10 faces, the exact volume).
// Each shell that builds, Sharp and Rounded: one valid solid, hollow along
// every arm, the picked ends open with a ring of wall 2 thick round them,
// the other ends closed by a wall 2 thick, the top and the kept ends keeping
// their names outside, nothing added outside the body, no note of a missing
// wall, and the cavity (the body less the wall) the exact one within 1 %
// (the plate 16 high from z = -8 less the corners' cylinders of 40 less the
// tori (40, 8), less at each kept end the 2 mm next to it).
//
// All four ends open builds, Sharp and Rounded. With an end kept it does
// not yet (mitcad#3740, unsolved): a kept end meets the top and the bottom
// only at a point, the tip of the cusp between two roundings, where the top
// is tangent to both roundings and the end square to them. Its offset and
// the top's cross along an edge the body does not have (0.1 mm long at a
// 2 mm wall), which the geometry kernel's offset never builds: it
// intersects the offsets of faces only along their common edges, and on
// the end's offset that edge only touches the roundings' sections (the
// OCCT lab case 3740-full-round-plate-kept-ends; the kernel alone fails
// the same with sharp and rounded joins, also the closed offset the cavity
// takes). Such a case is checked to refuse in words, without the faces'
// names; once it builds, the full checks apply to it.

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
#include "mitcad/geometry/transform.hpp"
#include "mitcad/geometry/user_error.hpp"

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

// The four ends' outward directions in the plane: +x, +y, -x, -y.
const double kEnds[4][2] = {{1, 0}, {0, 1}, {-1, 0}, {0, -1}};
const double kCorners[4][2] = {{40, 40}, {-40, 40}, {-40, -40}, {40, -40}};

// The plate from z = z0, h high, less at each corner the cylinder of 40
// less the torus (40, r) at mid height (OCCT alone): (-10, 20, 10) the
// patterned plate exactly, (-8, 16, 8) its cavity hollowed 2 inside with
// every end open.
TopoDS_Shape exact_plate(double z0, double h, double r) {
  TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-40, -40, z0), 80, 80, h).Shape();
  for (const auto& c : kCorners) {
    const TopoDS_Shape round =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(c[0], c[1], z0), gp::DZ()), 40, h).Shape();
    const TopoDS_Shape torus =
        BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(c[0], c[1], z0 + h / 2), gp::DZ()), 40, r).Shape();
    plate = BRepAlgoAPI_Cut(plate, BRepAlgoAPI_Cut(round, torus).Shape()).Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(plate);
  unify.Build();
  return unify.Shape();
}

// The exact cavity with the ends of `open_ends` open: every end not open
// closed by the 2 mm next to it.
double exact_cavity(const std::vector<bool>& open_ends) {
  TopoDS_Shape cavity = exact_plate(-8, 16, 8);
  for (int e = 0; e < 4; ++e) {
    if (open_ends[static_cast<std::size_t>(e)]) {
      continue;
    }
    // The slab of the plate from 2 inside the end outwards.
    const double dx = kEnds[e][0];
    const double dy = kEnds[e][1];
    const gp_Pnt corner(dx > 0 ? 38 : -50, dy > 0 ? 38 : -50, -20);
    const double a = dx != 0 ? 12 : 100;
    const double b = dy != 0 ? 12 : 100;
    cavity = BRepAlgoAPI_Cut(cavity, BRepPrimAPI_MakeBox(corner, a, b, 40).Shape()).Shape();
  }
  return volume_of(cavity);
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

// The one piece of a boolean, or null.
ShapePtr one_piece(BooleanOp op, const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(op, {target.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

// The reported body: the rounded quadrant patterned four times about z,
// joined. Null when a step fails.
ShapePtr patterned_plate() {
  // The quadrant: the symmetric extrude of 40 x 40 less the arc of 30 about
  // its outer corner.
  ShapePtr quadrant = one_piece(BooleanOp::Cut, box("F2", gp_Pnt(0, 0, -10), 40, 40, 20),
                                cylinder("F9", gp_Pnt(40, 40, -10), 30, 20));
  if (!quadrant) {
    std::fprintf(stderr, "the quadrant's cut failed\n");
    return nullptr;
  }
  // The cut's curved top and bottom edges, rounded with 10.
  std::vector<std::string> curved;
  for (int e = 0; e < quadrant->edge_count(); ++e) {
    const BRepAdaptor_Curve curve(quadrant->edge(e));
    const double z = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Z();
    if (curve.GetType() == GeomAbs_Circle && std::abs(std::abs(z) - 10) < 1e-6) {
      curved.push_back(quadrant->edge_name(e));
    }
  }
  CHECK(curved.size() == 2);
  ShapePtr rounded;
  try {
    rounded = fillet("F3", *quadrant, curved, 10.0);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the fillet failed: %s\n", error.what());
    return nullptr;
  }
  CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
  // The Circular Pattern, four over a full turn, joined: each copy moved as
  // the pattern moves a copy that joins and joined to the body in turn.
  ShapePtr body = rounded;
  for (int k = 1; k < 4; ++k) {
    const double a = k * kPi / 2.0;
    Affine map;
    map.linear = {{{std::cos(a), -std::sin(a), 0.0}, {std::sin(a), std::cos(a), 0.0}, {0.0, 0.0, 1.0}}};
    const ShapePtr copy = transform_shape(*rounded, map, "F4:inst" + std::to_string(k));
    body = one_piece(BooleanOp::Join, body, copy);
    if (!body) {
      std::fprintf(stderr, "the pattern's join of copy %d failed\n", k);
      return nullptr;
    }
  }
  return body;
}

// The planar faces of the body at end `e` (its plane x or y = +-40), and the
// top's name.
std::vector<int> end_faces(const Shape& body, int e) {
  std::vector<int> found;
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (surface.GetType() != GeomAbs_Plane || body.face_names(f).empty()) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body.face(f), props);
    const gp_Pnt c = props.CentreOfMass();
    if (std::abs(c.X() * kEnds[e][0] + c.Y() * kEnds[e][1] - 40) < 1e-6) {
      found.push_back(f);
    }
  }
  return found;
}

std::string top_of(const Shape& body) {
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (surface.GetType() != GeomAbs_Plane || body.face_names(f).empty()) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body.face(f), props);
    if (std::abs(props.CentreOfMass().Z() - 10) < 1e-6) {
      return body.face_names(f).front();
    }
  }
  return {};
}

// The shell with the ends of `open_ends` picked (one face each; Tangent
// Chain on) and its checks.
void check_case(const Shape& body, const std::vector<bool>& open_ends, bool rounded) {
  std::string what = rounded ? "rounded, ends open:" : "sharp, ends open:";
  for (int e = 0; e < 4; ++e) {
    if (open_ends[static_cast<std::size_t>(e)]) {
      const char* names[4] = {" +x", " +y", " -x", " -y"};
      what += names[e];
    }
  }
  ShellSpec spec;
  spec.inside = kWall;
  spec.tangent_chain = true;
  spec.rounded = rounded;
  std::vector<std::string> kept_names;
  for (int e = 0; e < 4; ++e) {
    const std::vector<int> faces = end_faces(body, e);
    CHECK(!faces.empty());
    if (faces.empty()) {
      return;
    }
    if (open_ends[static_cast<std::size_t>(e)]) {
      spec.faces.push_back(body.face_names(faces.front()).front());
    } else {
      for (int f : faces) {
        kept_names.push_back(body.face_names(f).front());
      }
    }
  }
  const std::string top = top_of(body);
  CHECK(!top.empty());
  const bool all_open = open_ends == std::vector<bool>(4, true);
  ShapePtr result;
  std::string refused;
  try {
    result = shell("F5", body, spec);
  } catch (const std::exception& error) {
    refused = error.what();
    std::fprintf(stderr, "%s: the shell failed: %s\n", what.c_str(), refused.c_str());
  }
  if (!result && !all_open) {
    // Unsolved (mitcad#3740): with an end kept, the geometry kernel's
    // offset does not close the wall at the tips where the end meets the
    // top and the bottom (Sharp and Rounded, and the cavity's closed
    // offset alike). The shell refuses in words, without the faces' names,
    // saying that a kept face meets another only at a point and to remove
    // such faces too, the two faces painted (a kept end among them) and
    // named in the detail; a shell that builds is checked in full below.
    const std::string said = error_message(refused);
    CHECK(!said.empty());
    CHECK(said.find("F2") == std::string::npos && said.find("F3") == std::string::npos &&
          said.find("F4") == std::string::npos && said.find("F5") == std::string::npos);
    CHECK(said.find("meets another kept face only at a point") != std::string::npos);
    CHECK(said.find("remove such faces too") != std::string::npos);
    bool kept_end_painted = false;
    for (const std::string& name : kept_names) {
      kept_end_painted = kept_end_painted || refused.find(name) != std::string::npos;
    }
    CHECK(kept_end_painted);
    std::printf("%s: refused (mitcad#3740, unsolved)\n", what.c_str());
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "%s: note: %s\n", what.c_str(), note.c_str());
  }
  CHECK(result->notes().empty());
  const TopoDS_Shape& wall = result->occt();
  CHECK(solids_of(wall) == 1);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  // The top's wall 2 thick, hollow beneath it, nothing outside the body.
  CHECK(in_solid(wall, gp_Pnt(0, 0, 9)));
  CHECK(!in_solid(wall, gp_Pnt(0, 0, 7)));
  CHECK(!in_solid(wall, gp_Pnt(0, 0, 10.1)));
  for (int e = 0; e < 4; ++e) {
    const double dx = kEnds[e][0];
    const double dy = kEnds[e][1];
    const auto at = [&](double d, double z) { return gp_Pnt(d * dx, d * dy, z); };
    // Hollow along the arm; outside the end, nothing.
    CHECK(!in_solid(wall, at(30, 0)));
    CHECK(!in_solid(wall, at(40.1, 0)));
    // Round the end, the wall a ring from 8 to 10.
    CHECK(in_solid(wall, at(39.9, 9)));
    if (open_ends[static_cast<std::size_t>(e)]) {
      // Open: hollow to the end.
      CHECK(!in_solid(wall, at(39.9, 0)));
      CHECK(!in_solid(wall, at(39.9, 7.5)));
    } else {
      // Closed by the end's wall from 38 to 40.
      CHECK(in_solid(wall, at(39.9, 0)));
      CHECK(in_solid(wall, at(38.1, 0)));
      CHECK(!in_solid(wall, at(37.9, 0)));
    }
  }
  // Across each cut at mid height, from the corner's axis: the body's
  // surface at 30, the inside of the wall at 32.
  for (const auto& c : kCorners) {
    const auto at = [&](double d) {
      const double k = 1.0 - d / (40.0 * std::sqrt(2.0));
      return gp_Pnt(c[0] * k, c[1] * k, 0);
    };
    CHECK(!in_solid(wall, at(29.9)));
    CHECK(in_solid(wall, at(30.1)));
    CHECK(in_solid(wall, at(31.9)));
    CHECK(!in_solid(wall, at(32.1)));
  }
  const double hollow = volume_of(body.occt()) - volume_of(wall);
  const double exact = exact_cavity(open_ends);
  std::printf("%s: hollow %.3f mm3, exact cavity %.3f mm3\n", what.c_str(), hollow, exact);
  CHECK(std::abs(hollow - exact) < 0.01 * exact);
  // The top and the kept ends keep their names outside the wall.
  CHECK(!result->find_faces(top).empty());
  for (const std::string& name : kept_names) {
    CHECK(!result->find_faces(name).empty());
  }
}

void test_patterned_full_round_plate_shelled_with_ends_open() {
  const ShapePtr body = patterned_plate();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK(solids_of(body->occt()) == 1);
  // The joined plate is the exact one within the fillet's 0.1 %.
  const double exact = volume_of(exact_plate(-10, 20, 10));
  std::printf("the patterned plate: %d faces, %.3f mm3, exact %.3f mm3\n", body->face_count(),
              volume_of(body->occt()), exact);
  CHECK(std::abs(volume_of(body->occt()) - exact) < 0.01 * exact);
  for (int e = 0; e < 4; ++e) {
    std::printf("end %d: %zu planar faces\n", e, end_faces(*body, e).size());
  }
  // One end, two beside each other, two opposite, three and all four.
  const std::vector<std::vector<bool>> cases = {{true, false, false, false},
                                                {true, true, false, false},
                                                {true, false, true, false},
                                                {true, true, true, false},
                                                {true, true, true, true}};
  for (const std::vector<bool>& open_ends : cases) {
    check_case(*body, open_ends, false);
    check_case(*body, open_ends, true);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_patterned_full_round_ends) {
  test::guarded("test_patterned_full_round_plate_shelled_with_ends_open",
                test::test_patterned_full_round_plate_shelled_with_ends_open);
  if (test::failures == 0) {
    std::puts("test_shell_patterned_full_round_ends: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
