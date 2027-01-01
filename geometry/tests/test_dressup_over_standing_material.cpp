// SPDX-License-Identifier: MIT
// A chamfer or rounding of a concave edge over material that stands free
// beside it, wholly or partly under what the dressup adds (W-549).
//
// The reported body: a post of radius 10, 20 high, on a plate 60 x 60 x 5, and
// a pin of radius 0.5, 1 high, about (0, 10.9), its foot between the post's and
// the contact of the foot's chamfer of 1.5 on the plate (11.5 from the axis).
// The geometry kernel took the pin's foot away with the plate's face there, and
// the whole pin with it: a valid solid, 0.318 mm3 short. Also: the pin's far
// side touching the contact and past it, a pin higher than the chamfer, the
// post's seam over the pin, the rounding, a pin on either side; and a wall's
// straight foot in a pocket with a square stud beside it. A stud with a blind
// bore down into the plate cannot be taken off its face: refused, or built
// with all of it. And pins that run into the post's wall and part its foot in two
// (W-550).
//
// Each result is one valid solid without a note, of the volume of the foot
// dressed without the pin and the pin joined to that.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_CurveType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/primitive.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

ShapePtr primitive_at(const std::string& feature, PrimitiveKind kind, const gp_Pnt& at, double a, double b, double c,
                      double seam = 0.0) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = kind;
  spec.frame = Frame();
  spec.frame.origin = at;
  spec.frame.x_axis = gp_Dir(std::cos(seam), std::sin(seam), 0.0);
  spec.frame.y_axis = gp_Dir(-std::sin(seam), std::cos(seam), 0.0);
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

ShapePtr combined(BooleanOp op, const ShapePtr& body, const ShapePtr& tool) {
  const BooleanResult made = boolean(op, {body.get()}, *tool);
  CHECK(made.pieces.size() == 1);
  return made.pieces.at(0).shape;
}

int solids_in(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
    ++count;
  }
  return count;
}

// The edges between a face of `a` and one of `b`.
std::vector<std::string> edges_between(const Shape& body, const std::string& a, const std::string& b) {
  std::vector<std::string> found;
  for (int e = 0; e < body.edge_count(); ++e) {
    const auto faces = body.edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0) {
      continue;
    }
    const auto is = [&](int f, const std::string& name) {
      return !body.face_names(f).empty() && body.face_names(f).front() == name;
    };
    if ((is(faces[0], a) && is(faces[1], b)) || (is(faces[0], b) && is(faces[1], a))) {
      found.push_back(body.edge_name(e));
    }
  }
  CHECK(!found.empty());
  return found;
}

ShapePtr dressed(const Shape& body, const std::vector<std::string>& edges, double size, bool rounded) {
  if (rounded) {
    return fillet("F9", body, edges, size);
  }
  ChamferSpec spec;
  spec.distance = size;
  return chamfer("F9", body, edges, spec);
}

// `whole` with `pins` joined, its edge between the faces `a` and `b` dressed,
// against the edge dressed without the pins and what of each pin (they stand apart)
// is outside that. Measured, not joined: a second pin joined to a bevel whose
// outline the first one touches is refused as not valid.
void check_over(const char* what, const ShapePtr& whole, const std::vector<ShapePtr>& pins, const std::string& a,
                const std::string& b, double size, bool rounded) {
  ShapePtr body = whole;
  const ShapePtr bare = dressed(*whole, edges_between(*whole, a, b), size, rounded);
  double wanted = volume_of(bare->occt());
  for (const ShapePtr& pin : pins) {
    body = combined(BooleanOp::Join, body, pin);
    wanted += volume_of(pin->occt()) - volume_of(BRepAlgoAPI_Common(pin->occt(), bare->occt()).Shape());
  }
  const double before = volume_of(body->occt());
  ShapePtr made;
  try {
    made = dressed(*body, edges_between(*body, a, b), size, rounded);
  } catch (const std::exception& error) {
    std::printf("%s: %s\n", what, error.what());
  }
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const double off = volume_of(made->occt()) - wanted;
  std::printf("%s: %.7f mm3 off, %d faces\n", what, off, made->face_count());
  CHECK(solids_in(made->occt()) == 1);
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  CHECK(std::abs(off) <= 1e-4);
  CHECK(made->notes().empty());
  bool bevel = false;
  for (int f = 0; f < made->face_count(); ++f) {
    CHECK(!made->face_names(f).empty());
    for (const std::string& name : made->face_names(f)) {
      bevel = bevel || name.compare(0, 3, "F9:") == 0;
    }
  }
  CHECK(bevel);
  CHECK(std::abs(volume_of(body->occt()) - before) <= 1e-9 * before);
}

ShapePtr post_on_plate(double seam_degrees) {
  return combined(BooleanOp::Join, primitive_at("F1", PrimitiveKind::Box, gp_Pnt(-30, -30, -5), 60, 60, 5),
                  primitive_at("F2", PrimitiveKind::Cylinder, gp_Pnt(0, 0, 0), 10, 0, 20, seam_degrees * kPi / 180.0));
}

ShapePtr pin_at(const std::string& feature, double y, double radius, double height) {
  return primitive_at(feature, PrimitiveKind::Cylinder, gp_Pnt(0, y, 0), radius, 0, height);
}

void test_post_foot_over_a_free_pin() {
  struct Case {
    const char* what;
    double seam, y, height;
    bool rounded, both_sides;
  };
  for (const Case& c : {
           Case{"the reported pin", -90, 10.9, 1, false, false},
           Case{"the post's seam over the pin", 90, 10.9, 1, false, false},
           Case{"its far side touching the contact", -90, 11, 1, false, false},
           Case{"past the contact", -90, 11.2, 1, false, false},
           Case{"higher than the chamfer", -90, 10.75, 3, false, false},
           Case{"rounded", -90, 10.75, 1, true, false},
           Case{"a pin on either side", 90, 10.9, 1, false, true},
       }) {
    std::vector<ShapePtr> pins{pin_at("F3", c.y, 0.5, c.height)};
    if (c.both_sides) {
      pins.push_back(pin_at("F4", -c.y, 0.5, c.height));
    }
    check_over(c.what, post_on_plate(c.seam), pins, "F1:top", "F2:side0", 1.5, c.rounded);
  }
}

// Pins that run into the post's wall and part its foot (W-550), chamfered by 1.5:
// port patch 8483 joins the two ends over such a pin, but built nothing with the
// post's seam a hair beside the pin's corner (at 94.85 degrees), nor with a wider
// pin on the other side, and no valid solid with a pin as high as the contact.
void test_post_foot_parted_by_pins() {
  struct Pin {
    double y, radius, height;
  };
  struct Case {
    const char* what;
    double seam;
    std::vector<Pin> pins;
    bool rounded;
  };
  const Pin low{10.5, 1, 1};
  const Pin wide{-11, 2, 1};
  for (const Case& c : {
           Case{"the seam a hair beside the pin's corner", 95, {low}, false},
           Case{"the same, rounded", 95, {low}, true},
           Case{"a wider pin on the other side", 0, {low, wide}, false},
           Case{"the same, the seam over the low pin", 90, {low, wide}, false},
           Case{"as high as the contact", -90, {{10.5, 1, 1.5}}, false},
           Case{"higher than the contact, past it", 95, {{10.6, 1, 3}}, false},
       }) {
    std::vector<ShapePtr> pins;
    for (const Pin& pin : c.pins) {
      pins.push_back(pin_at("F" + std::to_string(3 + pins.size()), pin.y, pin.radius, pin.height));
    }
    check_over(c.what, post_on_plate(c.seam), pins, "F1:top", "F2:side0", 1.5, c.rounded);
  }
  check_over("a square stump, the seam beside its corner", post_on_plate(95.5),
             {primitive_at("F3", PrimitiveKind::Box, gp_Pnt(-1, 9, 0), 2, 2.2, 1)}, "F1:top", "F2:side0", 1.5, false);
}

void test_wall_foot_over_a_square_stud() {
  const ShapePtr pocket =
      combined(BooleanOp::Cut, primitive_at("F1", PrimitiveKind::Box, gp_Pnt(0, 0, 0), 40, 30, 15),
               primitive_at("F2", PrimitiveKind::Box, gp_Pnt(5, 5, 5), 30, 20, 20));
  check_over("a square stud in a pocket", pocket,
             {primitive_at("F3", PrimitiveKind::Box, gp_Pnt(18, 5.5, 5), 2, 1, 2)}, "F2:bottom", "F2:side0", 2.0, false);
}

void test_bored_stud_is_not_lost() {
  ShapePtr body = combined(BooleanOp::Join, post_on_plate(-90), pin_at("F3", 10.9, 0.5, 1));
  body = combined(BooleanOp::Cut, body, primitive_at("F4", PrimitiveKind::Cylinder, gp_Pnt(0, 10.9, -1), 0.2, 0, 3));
  ShapePtr made;
  std::string words;
  try {
    made = dressed(*body, edges_between(*body, "F1:top", "F2:side0"), 1.5, false);
  } catch (const std::exception& error) {
    words = error.what();
  }
  std::printf("a bored stud: %s\n", made ? "built" : words.c_str());
  if (made) {
    const double all = volume_of(body->occt());
    CHECK(std::abs(volume_of(BRepAlgoAPI_Common(made->occt(), body->occt()).Shape()) - all) <= 1e-4);
  } else {
    CHECK(words.find("material standing on the face beside its edge") != std::string::npos);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(dressup_over_standing_material) {
  test::guarded("test_post_foot_over_a_free_pin", test::test_post_foot_over_a_free_pin);
  test::guarded("test_post_foot_parted_by_pins", test::test_post_foot_parted_by_pins);
  test::guarded("test_wall_foot_over_a_square_stud", test::test_wall_foot_over_a_square_stud);
  test::guarded("test_bored_stud_is_not_lost", test::test_bored_stud_is_not_lost);
  if (test::failures == 0) {
    std::puts("test_dressup_over_standing_material: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
